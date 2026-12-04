use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Instant;

use serde_json::Value;

use super::*;
use crate::core::fs::fault::FaultFs;
use crate::core::model::{
    CheckpointReason, DiffGranularity, DiffOpKind, RevisionMark, WriteResult,
};
use crate::core::revision::{Prepared, RoundInput, Rules, marks_with};
use crate::core::watch::CoreEvent;

const STASIUN: &str = "k7f3q2xd";
const ROOFTOP: &str = "r8w1n0te";
const DEPARTURE: &str = "d4p7rt2e";

fn table() -> Value {
    let text = std::fs::read_to_string(fixture_dir("contract/revision.json")).unwrap();
    serde_json::from_str(&text).unwrap()
}

fn case_marks(case: &Value, rules: Rules) -> Vec<[u32; 3]> {
    let rounds = case["rounds"].as_array().unwrap();
    let prepared: Vec<(u32, Option<Prepared>, HashSet<String>)> = rounds
        .iter()
        .map(|r| {
            let this = r["this"].as_str().map(Prepared::new);
            let mut moved = HashSet::new();
            let others: Vec<Prepared> = r["others"]
                .as_array()
                .unwrap()
                .iter()
                .map(|o| Prepared::new(o.as_str().unwrap()))
                .collect();
            for p in this.iter().chain(&others) {
                moved.extend(p.trimmed().map(str::to_string));
            }
            (r["n"].as_u64().unwrap() as u32, this, moved)
        })
        .collect();
    let inputs: Vec<RoundInput> = prepared
        .iter()
        .map(|(n, this, moved)| RoundInput {
            n: *n,
            this: this.as_ref(),
            moved,
        })
        .collect();
    let inputs = &inputs[inputs.len().saturating_sub(4)..];
    marks_with(case["body"].as_str().unwrap(), inputs, rules)
        .into_iter()
        .map(|m| [m.from, m.to, m.round])
        .collect()
}

fn want(case: &Value) -> Vec<[u32; 3]> {
    case["want"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| {
            let a = w.as_array().unwrap();
            [0, 1, 2].map(|i| a[i].as_u64().unwrap() as u32)
        })
        .collect()
}

fn well_formed(marks: &[[u32; 3]], body: &str) {
    let len = body.encode_utf16().count() as u32;
    let mut last = 0;
    for m in marks {
        assert!(m[0] < m[1], "empty mark {m:?}");
        assert!(m[0] >= last, "overlap or unsorted at {m:?}");
        assert!(m[1] <= len, "past the end {m:?}");
        last = m[1];
    }
}

fn project_marks(case: &Value) -> (Vec<[u32; 3]>, Vec<u32>) {
    let (_tmp, root) = copy_fixture("en-id");
    for r in case["rounds"].as_array().unwrap() {
        let n = r["n"].as_u64().unwrap() as u32;
        let dir = format!(".kalem/revisions/r{n}");
        if let Some(this) = r["this"].as_str() {
            put(&root, &format!("{dir}/{STASIUN}.md"), this);
        }
        for (i, other) in r["others"].as_array().unwrap().iter().enumerate() {
            put(
                &root,
                &format!("{dir}/other{i:03}.md"),
                other.as_str().unwrap(),
            );
        }
        put(
            &root,
            &format!("{dir}/round.yaml"),
            &crate::core::revision::round_yaml(n, T0, 1),
        );
    }
    let p = open(&root);
    let res = p
        .revision_marks(STASIUN, case["body"].as_str().unwrap())
        .unwrap();
    let marks = res.marks.iter().map(|m| [m.from, m.to, m.round]).collect();
    (marks, res.rounds)
}

#[test]
fn marks_follow_the_contract_table() {
    let t = table();
    let cases = t["marks"].as_array().unwrap();
    assert!(cases.len() >= 30, "the table has {} cases", cases.len());
    let mut names = HashSet::new();
    for case in cases {
        let name = case["name"].as_str().unwrap();
        assert!(names.insert(name), "duplicate case name {name}");
        let (got, rounds) = project_marks(case);
        assert_eq!(got, want(case), "case {name:?}");
        well_formed(&got, case["body"].as_str().unwrap());
        let ns: Vec<u32> = case["rounds"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["n"].as_u64().unwrap() as u32)
            .collect();
        assert_eq!(rounds, ns[ns.len().saturating_sub(4)..], "case {name:?}");
        assert_eq!(case_marks(case, Rules::CONTRACT), got, "case {name:?}");
    }
}

#[test]
fn each_rule_is_pinned_by_the_table() {
    let t = table();
    let cases = t["marks"].as_array().unwrap();
    let failing = |rules: Rules| {
        cases
            .iter()
            .filter(|c| case_marks(c, rules) != want(c))
            .map(|c| c["name"].as_str().unwrap().to_string())
            .collect::<Vec<_>>()
    };
    let moved_off = failing(Rules {
        moved: false,
        ..Rules::CONTRACT
    });
    let comments_kept = failing(Rules {
        strip: false,
        ..Rules::CONTRACT
    });
    let oldest_wins = failing(Rules {
        newest: false,
        ..Rules::CONTRACT
    });
    println!("mutation: moved rule off fails {moved_off:?}");
    println!("mutation: comments not stripped fails {comments_kept:?}");
    println!("mutation: oldest round wins fails {oldest_wins:?}");
    assert!(!moved_off.is_empty());
    assert!(!comments_kept.is_empty());
    assert!(!oldest_wins.is_empty());
}

const T0: &str = "2026-10-01T21:00:00+07:00";

fn extras() -> (TempDir, PathBuf, Project) {
    let (tmp, root) = copy_fixture("en-id");
    put(
        &root,
        "manuscript/kedatangan/crlf.md",
        "---\r\nid: crlfscen\r\ntitle: CRLF\r\n---\r\nLine one.\r\n\r\nLine two.\r\n",
    );
    put(
        &root,
        "codex/characters/mara.md",
        "---\nid: maraentr\ntitle: Mara\n---\nA character.\n",
    );
    put(
        &root,
        "research/notes.md",
        "---\nid: resnote1\ntitle: Notes\n---\nResearch text.\n",
    );
    let mut p = open(&root);
    p.set_clock(ManualClock::new(T0).clock());
    p.node_trash(ROOFTOP).unwrap();
    (tmp, root, p)
}

fn manuscript_ids(p: &Project) -> Vec<String> {
    fn walk(n: &crate::core::model::BinderNode, out: &mut Vec<String>) {
        match n.kind {
            crate::core::model::NodeKind::Doc => out.push(n.id.clone()),
            crate::core::model::NodeKind::Folder => n.children.iter().for_each(|c| walk(c, out)),
        }
    }
    let mut out = Vec::new();
    walk(&p.binder_tree().unwrap().manuscript, &mut out);
    out
}

fn path_of(p: &Project, id: &str) -> String {
    super::by_id(&p.binder_tree().unwrap(), id).path.clone()
}

fn body_on_disk(root: &Path, rel: &str) -> Vec<u8> {
    let bytes = std::fs::read(root.join(rel)).unwrap();
    crate::core::project::frontmatter::split_doc(&bytes)
        .body
        .to_vec()
}

fn revision_files(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut f = files(root);
    f.retain(|k, _| k.starts_with(".kalem/revisions/"));
    f
}

#[test]
fn a_round_holds_every_manuscript_body_byte_for_byte_and_round_yaml() {
    let (_t, root, mut p) = extras();
    assert_eq!(p.revision_status().unwrap().current, None);
    let s = p.revision_start().unwrap();
    let ids = manuscript_ids(&p);
    assert!(ids.contains(&"crlfscen".to_string()));
    assert_eq!(s.current, Some(1));
    assert_eq!(s.rounds.len(), 1);
    assert_eq!(s.rounds[0].started, T0);
    assert_eq!(s.rounds[0].docs as usize, ids.len());
    let got = revision_files(&root);
    let mut want: Vec<String> = ids
        .iter()
        .map(|id| format!(".kalem/revisions/r1/{id}.md"))
        .collect();
    want.push(".kalem/revisions/r1/round.yaml".into());
    want.sort();
    assert_eq!(got.keys().cloned().collect::<Vec<_>>(), want);
    for id in &ids {
        assert_eq!(
            got[&format!(".kalem/revisions/r1/{id}.md")],
            body_on_disk(&root, &path_of(&p, id)),
            "{id}"
        );
    }
    assert_eq!(
        got[".kalem/revisions/r1/crlfscen.md"], b"Line one.\r\n\r\nLine two.\r\n",
        "a CRLF scene stays CRLF"
    );
    for not in [ROOFTOP, "maraentr", "resnote1"] {
        assert!(
            !got.contains_key(&format!(".kalem/revisions/r1/{not}.md")),
            "{not}"
        );
    }
    assert_eq!(
        String::from_utf8(got[".kalem/revisions/r1/round.yaml"].clone()).unwrap(),
        format!("round: 1\nstarted: {T0}\ndocs: {}\n", ids.len())
    );
    let s = p.revision_start().unwrap();
    assert_eq!(s.current, Some(2));
    assert_eq!(s.rounds.iter().map(|r| r.n).collect::<Vec<_>>(), [1, 2]);
    assert!(
        !files(&root)
            .keys()
            .any(|k| k.ends_with(crate::core::fs::TMP_SUFFIX))
    );
}

#[test]
fn round_yaml_is_written_last_and_every_write_is_atomic() {
    let (_t, root) = copy_fixture("en-id");
    let fs = Arc::new(RecordingFs::default());
    let mut p = open_with(fs.clone(), &root);
    fs.renamed_to.lock().unwrap().clear();
    p.revision_start().unwrap();
    let writes: Vec<String> = fs
        .renamed_to
        .lock()
        .unwrap()
        .iter()
        .map(|w| {
            w.strip_prefix(&root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/")
        })
        .collect();
    assert_eq!(writes.len(), manuscript_ids(&p).len() + 1, "{writes:?}");
    assert_eq!(writes.last().unwrap(), ".kalem/revisions/r1/round.yaml");
    let mut paths: Vec<PathBuf> = writes.iter().map(|w| root.join(w)).collect();
    paths.push(root.join(".kalem/revisions/r1"));
    paths.push(root.join(".kalem/revisions"));
    assert!(p.handle_fs_events(&paths).is_empty());
}

#[test]
fn a_failed_start_leaves_no_round_and_the_retry_reuses_n_without_strays() {
    let (_t, root) = copy_fixture("en-id");
    let fs = Arc::new(FaultFs::default());
    let mut p = open_with(fs.clone(), &root);
    fs.ok_writes.store(2, Ordering::SeqCst);
    fs.fail_writes.store(1, Ordering::SeqCst);
    let e = p.revision_start().unwrap_err();
    assert_eq!(kind_of(e), "io");
    assert_eq!(p.revision_status().unwrap().current, None);
    let r1 = revision_files(&root);
    assert_eq!(r1.len(), 2, "two baselines, no round.yaml: {:?}", r1.keys());
    assert!(!r1.contains_key(".kalem/revisions/r1/round.yaml"));
    assert!(
        !files(&root)
            .keys()
            .any(|k| k.ends_with(crate::core::fs::TMP_SUFFIX))
    );
    put(&root, ".kalem/revisions/r1/zzzzzzzz.md", "stray\n");
    put(&root, ".kalem/revisions/r1/round.yaml", "round: 7\n");
    let s = p.revision_start().unwrap();
    assert_eq!(s.current, Some(1));
    let r1 = revision_files(&root);
    assert!(!r1.contains_key(".kalem/revisions/r1/zzzzzzzz.md"));
    assert_eq!(r1.len(), manuscript_ids(&p).len() + 1);
    let (_t2, root2) = copy_fixture("en-id");
    let fs2 = Arc::new(FaultFs::failing_renames(100));
    let mut p2 = open_with(fs2, &root2);
    assert_eq!(kind_of(p2.revision_start().unwrap_err()), "busy");
    assert_eq!(p2.revision_status().unwrap().current, None);
}

#[test]
fn folders_without_a_valid_round_yaml_are_not_rounds_and_are_never_deleted() {
    let (_t, root) = copy_fixture("en-id");
    put(&root, ".kalem/revisions/r2/k7f3q2xd.md", "x\n");
    put(
        &root,
        ".kalem/revisions/r2/round.yaml",
        "round: 3\nstarted: x\ndocs: 1\n",
    );
    put(&root, ".kalem/revisions/r3/round.yaml", "not: [yaml\n");
    put(
        &root,
        ".kalem/revisions/rX/round.yaml",
        "round: 1\nstarted: x\ndocs: 0\n",
    );
    put(
        &root,
        ".kalem/revisions/r02/round.yaml",
        "round: 2\nstarted: x\ndocs: 0\n",
    );
    put(&root, ".kalem/revisions/r4/k7f3q2xd.md", "no round.yaml\n");
    put(
        &root,
        ".kalem/revisions/notes.txt",
        "a file of the writer's\n",
    );
    let mut p = open(&root);
    let s = p.revision_status().unwrap();
    assert!(s.rounds.is_empty() && s.current.is_none(), "{s:?}");
    let before = revision_files(&root);
    p.revision_start().unwrap();
    let ended = p.revision_end().unwrap();
    assert!(ended.status.rounds.is_empty());
    assert_eq!(
        revision_files(&root),
        before,
        "only the complete round went"
    );
}

fn with_store() -> (TempDir, PathBuf, Project) {
    let (tmp, root) = copy_fixture("en-id");
    let mut p = open(&root);
    p.set_clock(ManualClock::new(T0).clock());
    with_history(&mut p, &tmp.path().join("appdata/repos"));
    p.history_checkpoint(CheckpointReason::Manual).unwrap();
    (tmp, root, p)
}

#[test]
fn finishing_takes_a_checkpoint_that_brings_the_rounds_back() {
    let (_t, root, mut p) = with_store();
    let versions = p.history_list(None).unwrap().len();
    let e = p.revision_end().unwrap();
    assert!(e.checkpoint.is_none() && e.status.rounds.is_empty());
    assert_eq!(p.history_list(None).unwrap().len(), versions);

    p.revision_start().unwrap();
    p.revision_start().unwrap();
    let rounds = revision_files(&root);
    let e = p.revision_end().unwrap();
    let cp = e.checkpoint.expect("history is on");
    assert_eq!(cp.reason, Some(CheckpointReason::BeforeRevisionEnd));
    assert!(e.status.rounds.is_empty() && e.status.current.is_none());
    assert!(revision_files(&root).is_empty());
    assert!(
        root.join(".kalem/revisions").is_dir(),
        "the folder itself stays"
    );
    p.history_restore(None, &cp.id).unwrap();
    assert_eq!(revision_files(&root), rounds, "byte-identical");
    assert_eq!(p.revision_status().unwrap().current, Some(2));
}

#[test]
fn finishing_with_history_off_still_ends() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    p.revision_start().unwrap();
    let e = p.revision_end().unwrap();
    assert!(e.checkpoint.is_none());
    assert!(e.status.rounds.is_empty());
    assert!(revision_files(&root).is_empty());
}

#[test]
fn a_per_device_store_commits_the_baselines_with_the_next_checkpoint() {
    let tmp = tempfile::tempdir().unwrap();
    let sync = tmp.path().join("Sync");
    std::fs::create_dir_all(sync.join(".stfolder")).unwrap();
    let novel = sync.join("Novel");
    super::copy_dir(&fixture_dir("en-id"), &novel);
    let mut p = open(&novel);
    with_history(&mut p, &tmp.path().join("appdata/repos"));
    p.history_checkpoint(CheckpointReason::Manual).unwrap();
    let status = p.history_status().unwrap();
    assert!(
        !status
            .git_dir
            .as_deref()
            .unwrap()
            .starts_with(&*novel.to_string_lossy()),
        "per device: the store is outside the synced folder"
    );
    p.revision_start().unwrap();
    p.history_checkpoint(CheckpointReason::Manual).unwrap();
    let repo = git2::Repository::open(status.git_dir.unwrap()).unwrap();
    let tree = repo.head().unwrap().peel_to_tree().unwrap();
    let mut held = Vec::new();
    tree.walk(git2::TreeWalkMode::PreOrder, |dir, e| {
        held.push(format!("{dir}{}", e.name().unwrap()));
        git2::TreeWalkResult::Ok
    })
    .unwrap();
    assert!(
        held.contains(&".kalem/revisions/r1/round.yaml".to_string()),
        "{held:?}"
    );
    assert!(held.contains(&format!(".kalem/revisions/r1/{STASIUN}.md")));
}

fn revisions_events(events: &[CoreEvent]) -> Vec<&crate::core::model::RevisionStatus> {
    events
        .iter()
        .filter_map(|e| match e {
            CoreEvent::Revisions(s) => Some(s),
            _ => None,
        })
        .collect()
}

#[test]
fn rounds_from_another_device_send_the_new_status() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    p.revision_start().unwrap();
    let body = body_on_disk(&root, &path_of(&p, STASIUN));
    std::fs::create_dir_all(root.join(".kalem/revisions/r2")).unwrap();
    std::fs::write(
        root.join(format!(".kalem/revisions/r2/{STASIUN}.md")),
        &body,
    )
    .unwrap();
    std::fs::write(
        root.join(".kalem/revisions/r2/round.yaml"),
        "round: 2\nstarted: 2026-10-20T22:15:00+07:00\ndocs: 1\n",
    )
    .unwrap();
    let ev = p.handle_fs_events(&[
        root.join(".kalem/revisions/r2"),
        root.join(format!(".kalem/revisions/r2/{STASIUN}.md")),
        root.join(".kalem/revisions/r2/round.yaml"),
    ]);
    let s = revisions_events(&ev);
    assert_eq!(s.len(), 1, "{ev:?}");
    assert_eq!(s[0].current, Some(2));
    let d = p.doc_read(STASIUN).unwrap();
    let m = p
        .revision_marks(STASIUN, &format!("{}\nMore.\n", d.body))
        .unwrap();
    assert_eq!(m.rounds, [1, 2]);
    assert_eq!(m.marks.last().unwrap().round, 2);
    std::fs::remove_dir_all(root.join(".kalem/revisions/r2")).unwrap();
    let ev = p.handle_fs_events(&[
        root.join(".kalem/revisions/r2"),
        root.join(".kalem/revisions/r2/round.yaml"),
    ]);
    assert_eq!(revisions_events(&ev)[0].current, Some(1));
}

#[test]
fn a_conflict_copy_in_revisions_is_no_baseline_and_no_sync_conflict() {
    let (_t, root) = copy_fixture("en-id");
    let mut p = open(&root);
    p.revision_start().unwrap();
    let d = p.doc_read(STASIUN).unwrap();
    let body = format!("{}\nA new line.\n", d.body);
    let before = p.revision_marks(STASIUN, &body).unwrap();
    for name in [
        format!("{STASIUN} (conflicted copy 2026-10-22).md"),
        format!("{STASIUN}.sync-conflict-20261022-101010-ABCDEFG.md"),
    ] {
        let rel = format!(".kalem/revisions/r1/{name}");
        put(&root, &rel, "Totally different.\n");
        let ev = p.handle_fs_events(&[root.join(&rel)]);
        assert!(ev.is_empty(), "{ev:?}");
    }
    assert_eq!(p.revision_marks(STASIUN, &body).unwrap(), before);
    drop(p);
    let p = open(&root);
    assert!(p.shared().conflicts_list().unwrap().is_empty());
}

#[test]
fn only_manuscript_docs_get_marks() {
    let (_t, _root, mut p) = extras();
    let none = p.revision_marks(STASIUN, "x").unwrap();
    assert!(
        none.rounds.is_empty() && none.marks.is_empty(),
        "no round yet"
    );
    p.revision_start().unwrap();
    for id in [ROOFTOP, "maraentr", "resnote1"] {
        let m = p.revision_marks(id, "Anything new.").unwrap();
        assert!(m.rounds.is_empty() && m.marks.is_empty(), "{id}: {m:?}");
    }
    assert_eq!(
        kind_of(p.revision_marks("nosuchid", "x").unwrap_err()),
        "not_found"
    );
    let d = p.doc_read(STASIUN).unwrap();
    let kept = d.body.trim_end();
    let body = format!("{kept}\n\nAdded at the end.\n");
    let m = p.revision_marks(STASIUN, &body).unwrap();
    assert_eq!(m.rounds, [1]);
    let at = kept.encode_utf16().count() as u32 + 2;
    assert_eq!(
        m.marks,
        [RevisionMark {
            from: at,
            to: at + "Added at the end.".len() as u32,
            round: 1
        }]
    );
}

#[test]
fn a_scene_made_after_the_round_is_all_new() {
    let (_t, _root) = copy_fixture("en-id");
    let mut p = open(&_root);
    p.revision_start().unwrap();
    let tree = p.binder_tree().unwrap();
    let id = p
        .node_create(
            &tree.manuscript.id,
            crate::core::model::NodeKind::Doc,
            "New",
            None,
            None,
        )
        .unwrap()
        .id;
    let m = p.revision_marks(&id, "Fresh words.").unwrap();
    assert_eq!(
        m.marks,
        [RevisionMark {
            from: 0,
            to: 12,
            round: 1
        }]
    );
}

#[test]
fn compare_is_the_canonical_diff_from_the_round_start() {
    let (_t, _root) = copy_fixture("en-id");
    let mut p = open(&_root);
    let before = p.doc_read(STASIUN).unwrap();
    p.revision_start().unwrap();
    let new_body = before.body.replace("Mara", "Mara Sari");
    assert!(matches!(
        p.doc_write(STASIUN, &new_body, &before.hash).unwrap(),
        WriteResult::Written { .. }
    ));
    for g in [DiffGranularity::Word, DiffGranularity::Char] {
        let d = p.revision_compare(STASIUN, 1, g).unwrap();
        assert_eq!(d, crate::core::diff::diff(&before.body, &new_body, g));
        assert!(d.ops.iter().any(|o| o.kind == DiffOpKind::Insert));
    }
    let tree = p.binder_tree().unwrap();
    let id = p
        .node_create(
            &tree.manuscript.id,
            crate::core::model::NodeKind::Doc,
            "Later",
            None,
            None,
        )
        .unwrap()
        .id;
    let h = p.doc_read(&id).unwrap().hash;
    p.doc_write(&id, "Born later.\n", &h).unwrap();
    assert_eq!(
        p.revision_compare(&id, 1, DiffGranularity::Word).unwrap(),
        crate::core::diff::diff("", "Born later.\n", DiffGranularity::Word)
    );
    assert_eq!(
        kind_of(
            p.revision_compare(STASIUN, 2, DiffGranularity::Word)
                .unwrap_err()
        ),
        "not_found"
    );
    assert_eq!(
        kind_of(
            p.revision_compare("nosuchid", 1, DiffGranularity::Word)
                .unwrap_err()
        ),
        "not_found"
    );
    assert_eq!(
        kind_of(
            p.revision_compare(DEPARTURE, 1, DiffGranularity::Word)
                .unwrap_err()
        ),
        "invalid"
    );
}

#[test]
fn compile_output_is_the_same_with_and_without_rounds() {
    use crate::core::export::{self, ir, pdf};
    use crate::core::model::CompileFormat;
    let (_t, _root, mut p) = super::compile::fixture("en");
    let render = |p: &Project| -> Vec<Vec<u8>> {
        CompileFormat::ALL
            .iter()
            .map(|f| {
                let preset = export::default_preset(*f);
                let input = p.compile_input(&preset).unwrap();
                let mut book = ir::build(&input, preset.front_matter, &mut |_, _| {});
                ir::load_images(&mut book, &crate::core::fs::StdFs, &input.root);
                let out = export::render(
                    &book,
                    &preset,
                    pdf::bundled_fonts(),
                    "2026-01-01T00:00:00Z",
                    "book",
                )
                .unwrap();
                out.bytes
            })
            .collect()
    };
    let parts = |bytes: &[u8]| -> BTreeMap<String, Vec<u8>> {
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes.to_vec())).unwrap();
        (0..z.len())
            .map(|i| {
                let mut f = z.by_index(i).unwrap();
                let mut b = Vec::new();
                std::io::Read::read_to_end(&mut f, &mut b).unwrap();
                (f.name().to_string(), b)
            })
            .filter(|(n, _)| n != "docProps/core.xml")
            .collect()
    };
    let normal = |bytes: &[u8]| -> (Vec<Vec<u8>>, BTreeMap<String, String>) {
        let re = regex::Regex::new(r"rId(Image|Hyperlink)\d+(\.\w+)?").unwrap();
        let mut media = Vec::new();
        let mut xml = BTreeMap::new();
        for (name, b) in parts(bytes) {
            if name.starts_with("word/media/") {
                media.push(b);
            } else {
                let text = String::from_utf8_lossy(&b);
                let mut text = re.replace_all(&text, "rId$1").into_owned();
                if name.ends_with(".rels") {
                    let mut tags: Vec<&str> = text.split('<').collect();
                    tags.sort();
                    text = tags.join("<");
                }
                xml.insert(name, text);
            }
        }
        media.sort();
        (media, xml)
    };
    let without = render(&p);
    p.revision_start().unwrap();
    p.revision_start().unwrap();
    let with = render(&p);
    for (i, f) in CompileFormat::ALL.iter().enumerate() {
        if *f == CompileFormat::Docx {
            let ((ma, xa), (mb, xb)) = (normal(&without[i]), normal(&with[i]));
            assert!(ma == mb, "DOCX media differ");
            let differ: Vec<&String> = xa.keys().filter(|k| xa.get(*k) != xb.get(*k)).collect();
            assert!(
                differ.is_empty() && xa.len() == xb.len(),
                "{f:?}: {differ:?} differ"
            );
        } else {
            assert!(without[i] == with[i], "{f:?} differs");
        }
    }
}

#[test]
fn compile_search_counts_and_mentions_never_read_the_rounds() {
    use crate::core::model::{SearchQuery, SearchScope, SessionMode};
    let (_t, root) = copy_fixture("compile");
    let fs = Arc::new(RecordingFs::default());
    let mut p = open_with(fs.clone(), &root);
    p.revision_start().unwrap();
    fs.reads.lock().unwrap().clear();
    for f in crate::core::model::CompileFormat::ALL {
        p.compile_input(&crate::core::export::default_preset(f))
            .unwrap();
    }
    p.search(&SearchQuery {
        text: "the".into(),
        regex: false,
        case: false,
        whole_word: false,
        fields: Vec::new(),
        scope: SearchScope::Manuscript,
    })
    .unwrap();
    p.session_status(SessionMode::AppOpened).unwrap();
    p.binder_tree().unwrap();
    for e in p.codex_list().unwrap() {
        p.mentions(&e.id).unwrap();
    }
    assert!(fs.reads_under(&root.join(".kalem/revisions")).is_empty());
}

fn long_scene(skip: impl Fn(usize) -> bool) -> String {
    let mut out = String::new();
    for i in 0..1100 {
        if skip(i) {
            continue;
        }
        out.push_str(&format!(
            "Sentence {i} drifts past the harbour lights again."
        ));
        out.push(if i % 8 == 7 { '\n' } else { ' ' });
        if i % 8 == 7 {
            out.push('\n');
        }
    }
    out
}

#[test]
#[ignore = "timing: scripts/check-m1.sh runs it alone (cargo test -- --ignored --test-threads=1)"]
fn marks_of_a_60_kb_scene_with_two_rounds_take_at_most_30_ms() {
    let (_t, root) = copy_fixture("en-id");
    let body = long_scene(|_| false);
    assert!(body.len() > 55_000, "{}", body.len());
    put(
        &root,
        "manuscript/long.md",
        &format!("---\nid: longscen\ntitle: Long\n---\n{body}"),
    );
    for (n, every) in [(1, 20), (2, 50)] {
        let dir = format!(".kalem/revisions/r{n}");
        put(
            &root,
            &format!("{dir}/longscen.md"),
            &long_scene(|i| i % every == 0),
        );
        put(
            &root,
            &format!("{dir}/round.yaml"),
            &format!("round: {n}\nstarted: {T0}\ndocs: 1\n"),
        );
    }
    let mut cold_ms = f64::MAX;
    for _ in 0..3 {
        let p = open(&root);
        let t = Instant::now();
        p.revision_marks("longscen", &body).unwrap();
        cold_ms = cold_ms.min(t.elapsed().as_secs_f64() * 1000.0);
    }
    let p = open(&root);
    let cold = p.revision_marks("longscen", &body).unwrap();
    let mut best = f64::MAX;
    for _ in 0..5 {
        let t = Instant::now();
        let m = p.revision_marks("longscen", &body).unwrap();
        best = best.min(t.elapsed().as_secs_f64() * 1000.0);
        assert_eq!(m, cold);
    }
    let r1 = cold.marks.iter().filter(|m| m.round == 1).count();
    let r2 = cold.marks.iter().filter(|m| m.round == 2).count();
    println!(
        "revision_marks: 60 KB scene ({} bytes), 2 rounds, {} marks ({r1} round 1, {r2} round 2): \
         first call {cold_ms:.1} ms (reads the baselines), then {best:.1} ms",
        body.len(),
        cold.marks.len()
    );
    assert_eq!(r2, (0..1100).filter(|i| i % 50 == 0).count());
    assert_eq!(r1, (0..1100).filter(|i| i % 20 == 0 && i % 50 != 0).count());
    assert!(best <= 30.0, "revision_marks took {best:.1} ms");
    assert!(
        cold_ms <= 60.0,
        "the first revision_marks took {cold_ms:.1} ms"
    );
}
