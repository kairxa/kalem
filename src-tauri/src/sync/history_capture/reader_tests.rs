use git2::Oid;

use super::reader::{
    ANCESTRY_PER_TURN, CaptureReader, Discovery, Park, RawEntry, TreeScan, TreeTurn,
};
use crate::core::git::checkpoint::{CheckpointProofError, Omissions, capture_fixture::Fixture};

pub(super) fn reader(fx: &Fixture, start: Option<Oid>, signed: bool) -> CaptureReader {
    CaptureReader::open(fx.root(), fx.repo.path(), fx.context(start, signed).into())
        .unwrap_or_else(|error| panic!("cannot open fixture: {error:?}"))
}

pub(super) fn scan(reader: &CaptureReader, tip: Oid) -> Result<TreeScan, Park> {
    let mut walk = reader.interval(Some(tip));
    loop {
        match walk.discovery_turn()? {
            Discovery::Walking => {}
            Discovery::Version(oid, scan) => {
                assert_eq!(oid, tip);
                return scan;
            }
            Discovery::Done => panic!("the interval lost {tip}"),
        }
    }
}

fn entries(scan: &mut TreeScan) -> Result<Vec<RawEntry>, Park> {
    let mut entries = Vec::new();
    loop {
        match scan.tree_turn()? {
            TreeTurn::Entries(batch) => entries.extend(batch),
            TreeTurn::Complete => return Ok(entries),
        }
    }
}

#[test]
fn l3_c2a_reader_oldest_first_after_bounded_first_parent_discovery() {
    let fx = Fixture::new();
    let tree = fx.project_tree(&[]);
    let start = fx.version(tree, &[], None);
    let mut expected = vec![start];
    for _ in 0..(2 * ANCESTRY_PER_TURN + 1) {
        expected.push(fx.version(
            tree,
            &expected[expected.len() - 1..],
            Some(&Omissions::default()),
        ));
    }
    let read = reader(&fx, Some(start), true);
    let mut walk = read.interval(expected.last().copied());
    for _ in 0..2 {
        assert!(matches!(walk.discovery_turn().unwrap(), Discovery::Walking));
    }
    let mut actual = Vec::new();
    loop {
        match walk.discovery_turn().unwrap() {
            Discovery::Walking => {}
            Discovery::Version(oid, scan) => {
                assert!(scan.is_ok());
                actual.push(oid);
            }
            Discovery::Done => break,
        }
    }
    assert_eq!(actual, expected[1..]);
    let other = fx.version(
        fx.project_tree(&[(b"different", 0o100644, fx.blob(b"side"))]),
        &[],
        None,
    );
    let unrelated = reader(&fx, Some(other), true);
    let mut walk = unrelated.interval(expected.last().copied());
    let result = loop {
        match walk.discovery_turn() {
            Ok(Discovery::Walking) => {}
            value => break value,
        }
    };
    assert!(matches!(result, Err(Park::OutsideInterval)));
}

#[test]
fn l3_c2a_reader_uses_git_bytes_after_worktree_edits_and_pack() {
    let fx = Fixture::new();
    let old = fx.blob(b"checkpoint bytes");
    let tree = fx.project_tree(&[(b"scene.md", 0o100755, old)]);
    let tip = fx.version(tree, &[], Some(&Omissions::default()));
    fx.repo
        .reference("refs/heads/fixture", tip, true, "fixture")
        .unwrap();
    std::fs::write(fx.root().join("scene.md"), b"later working-tree bytes").unwrap();
    let status = std::process::Command::new("git")
        .args(["repack", "-ad"])
        .current_dir(fx.root())
        .status()
        .unwrap();
    assert!(status.success());
    let read = reader(&fx, None, true);
    let mut scan = scan(&read, tip).unwrap();
    let raw = entries(&mut scan).unwrap();
    assert_eq!(
        raw.iter().find(|entry| entry.path == "scene.md"),
        Some(&RawEntry {
            path: "scene.md".into(),
            mode: 0o100755,
            oid: old,
            size: Some(16),
        })
    );
    assert_eq!(
        scan.blob(raw[1].oid, raw[1].size.unwrap()).unwrap(),
        b"checkpoint bytes"
    );
}

#[test]
fn l3_c2a_reader_parks_unprovable_unsigned_merge_and_copied_repository() {
    let fx = Fixture::new();
    let tree = fx.project_tree(&[]);
    let unsigned = fx.version(tree, &[], None);
    let signed = fx.version(tree, &[unsigned], Some(&Omissions::default()));
    let merge = fx.version(tree, &[signed, unsigned], Some(&Omissions::default()));
    assert!(matches!(
        scan(&reader(&fx, Some(unsigned), false), signed),
        Err(Park::Proof(CheckpointProofError::Unprovable))
    ));
    assert!(matches!(
        scan(&reader(&fx, None, true), unsigned),
        Err(Park::Proof(CheckpointProofError::Invalid))
    ));
    assert!(matches!(
        scan(&reader(&fx, Some(signed), true), merge),
        Err(Park::Proof(CheckpointProofError::Invalid))
    ));
    let copy = Fixture::new();
    assert!(matches!(
        CaptureReader::open(copy.root(), copy.repo.path(), fx.context(None, true).into()),
        Err(Park::Binding)
    ));
}

#[test]
fn l3_c2a_reader_parks_raw_invalid_case_twins_and_unreadable_subtrees() {
    let fx = Fixture::new();
    let blob = fx.blob(b"regular");
    for (entries_at_root, expected) in [
        (
            vec![(b"raw-\xff".as_slice(), 0o100644, blob)],
            Park::Name(b"raw-\xff".to_vec()),
        ),
        (
            vec![(b"CON.txt".as_slice(), 0o100644, blob)],
            Park::Name(b"CON.txt".to_vec()),
        ),
        (
            vec![
                (b"part", 0o040000, fx.raw_tree(&[(b"One", 0o100644, blob)])),
                (b"PART", 0o040000, fx.raw_tree(&[(b"Two", 0o100644, blob)])),
            ],
            Park::CaseTwin("part".into()),
        ),
        (
            vec![(b"incomplete".as_slice(), 0o040000, Oid::ZERO_SHA1)],
            Park::Unreadable,
        ),
        (
            vec![(b"missing-blob".as_slice(), 0o100644, Oid::ZERO_SHA1)],
            Park::Unreadable,
        ),
    ] {
        let tree = fx.project_tree(&entries_at_root);
        let oid = fx.version(tree, &[], Some(&Omissions::default()));
        let read = reader(&fx, None, true);
        assert_eq!(
            entries(&mut scan(&read, oid).unwrap()).unwrap_err(),
            expected
        );
    }
}

#[test]
fn l3_c2a_reader_parks_invalid_names_even_with_an_excluded_suffix() {
    let fx = Fixture::new();
    let raw = b"bad\\name~";
    let tree = fx.project_tree(&[(raw, 0o100644, fx.blob(b"bytes"))]);
    let tip = fx.version(tree, &[], Some(&Omissions::default()));
    let read = reader(&fx, None, true);
    assert!(
        matches!(entries(&mut scan(&read, tip).unwrap()), Err(Park::Name(name)) if name == raw)
    );
}
