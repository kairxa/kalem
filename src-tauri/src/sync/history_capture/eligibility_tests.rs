use git2::Oid;
use kalem_sync_engine::hist::Omission as Reason;
use kalem_sync_engine::model::IdentOf;

use super::eligibility::{Eligibility, EligibleTree};
use super::reader::{CaptureReader, Park};
use super::reader_tests::{reader, scan};
use crate::core::git::MAX_FILE;
use crate::core::git::checkpoint::{Omission, OmissionKind, Omissions, capture_fixture::Fixture};

pub(super) fn collect(read: &CaptureReader, tip: Oid, file_max: u64) -> Result<EligibleTree, Park> {
    let mut eligible = Eligibility::new(scan(read, tip)?, file_max)?;
    while !eligible.turn()? {}
    Ok(eligible.finish().expect("complete eligibility"))
}

fn scene(id: &str) -> Vec<u8> {
    format!("---\nid: {id}\ntitle: Scene\n---\nImmutable scene.\n").into_bytes()
}

fn reason(tree: &EligibleTree, path: &str, want: Reason) {
    assert!(
        tree.coverage.omitted.get(path) == Some(&want),
        "{path} missing its omission"
    );
}

#[test]
fn l3_c2a_eligibility_exact_plaintext_limits_and_paid_inclusion() {
    let fx = Fixture::new();
    let sizes = [
        ("trial-limit", 5_000_000),
        ("trial-over", 5_000_001),
        ("history-limit", MAX_FILE),
        ("history-over", MAX_FILE + 1),
    ];
    let paths: Vec<_> = sizes
        .iter()
        .map(|&(path, size)| {
            (
                path.as_bytes(),
                0o100644,
                fx.blob(&vec![b'a'; size as usize]),
            )
        })
        .collect();
    let tree = fx.project_tree(&paths);
    let omitted = Omissions {
        omissions: vec![Omission {
            path: b"stager-skipped".to_vec(),
            kind: OmissionKind::TooLarge,
        }],
        overflow_scope: None,
    };
    let trial_tip = fx.version(tree, &[], Some(&omitted));
    let paid_tip = fx.version(tree, &[trial_tip], Some(&omitted));
    let read = reader(&fx, None, true);
    let trial = collect(&read, trial_tip, 5_000_000).unwrap();
    assert_eq!(trial.files["trial-limit"].size, 5_000_000);
    for path in [
        "trial-over",
        "history-limit",
        "history-over",
        "stager-skipped",
    ] {
        assert!(!trial.files.contains_key(path));
        reason(&trial, path, Reason::TooLarge);
    }
    let paid_read = reader(&fx, Some(trial_tip), true);
    let paid = collect(&paid_read, paid_tip, 60_000_000).unwrap();
    assert_eq!(paid.files["trial-over"].size, 5_000_001);
    assert_eq!(paid.files["history-limit"].size, 20 * 1024 * 1024);
    assert_eq!(paid.coverage.file_max, 60_000_000);
    reason(&paid, "history-over", Reason::TooLarge);
    reason(&paid, "stager-skipped", Reason::TooLarge);
}

#[test]
fn l3_c2a_eligibility_modes_ai_ignored_and_onedrive_pairs() {
    let fx = Fixture::new();
    let a = fx.blob(&scene("a1234567"));
    let b = fx.blob(&scene("b1234567"));
    let manuscript = fx.raw_tree(&[
        (b"scene.md", 0o100755, a),
        (b"scene-LAPTOP.md", 0o100644, a),
        (b"scene-OTHER.md", 0o100644, b),
        (b"orphan-LAPTOP.md", 0o100644, b),
        (b"report-FINAL.pdf", 0o100644, a),
        (b"report.pdf", 0o100644, a),
        (b"sym.md", 0o120000, a),
        (b"submodule", 0o160000, Oid::ZERO_SHA1),
    ]);
    let ai = fx.raw_tree(&[(b"chat.json", 0o100644, a)]);
    let kalem = fx.raw_tree(&[(b"ai", 0o040000, ai)]);
    let ignored = fx.raw_tree(&[(b"tracked.txt", 0o100664, a)]);
    let tree = fx.project_tree(&[
        (b"manuscript", 0o040000, manuscript),
        (b".kalem", 0o040000, kalem),
        (b"ignored", 0o040000, ignored),
        (b"ignored-sibling", 0o100644, a),
    ]);
    let omitted = Omissions {
        omissions: vec![Omission {
            path: b"ignored".to_vec(),
            kind: OmissionKind::Excluded,
        }],
        overflow_scope: None,
    };
    let tip = fx.version(tree, &[], Some(&omitted));
    let read = reader(&fx, None, true);
    let tree = collect(&read, tip, 5_000_000).unwrap();
    let identity = &tree.files["manuscript/scene.md"].identity;
    assert!(matches!(identity, IdentOf::Id(i) if i.as_str() == "a1234567"));
    for path in [
        "manuscript/scene-OTHER.md",
        "manuscript/orphan-LAPTOP.md",
        "manuscript/report-FINAL.pdf",
        "ignored-sibling",
    ] {
        assert!(tree.files.contains_key(path), "{path}");
    }
    for path in ["manuscript/scene-LAPTOP.md", ".kalem/ai", "ignored"] {
        reason(&tree, path, Reason::Excluded);
    }
    for path in ["manuscript/submodule", "manuscript/sym.md"] {
        reason(&tree, path, Reason::Unsupported);
    }
    assert_eq!(tree.files.len(), 7);
}

#[test]
fn l3_c2a_eligibility_overflow_scope_and_invalid_signed_names() {
    let fx = Fixture::new();
    let blob = fx.blob(b"content");
    let dir = fx.raw_tree(&[(b"uncertain.txt", 0o100644, blob)]);
    let tree = fx.project_tree(&[(b"dir", 0o040000, dir), (b"dir-sibling", 0o100644, blob)]);
    let read = reader(&fx, None, true);
    for scope in [b"dir".to_vec(), Vec::new()] {
        let omitted = Omissions {
            omissions: vec![Omission {
                path: b"stager-skipped".to_vec(),
                kind: OmissionKind::TooLarge,
            }],
            overflow_scope: Some(scope.clone()),
        };
        let tip = fx.version(tree, &[], Some(&omitted));
        let eligible = collect(&read, tip, 5_000_000).unwrap();
        assert_eq!(
            eligible.coverage.unknown.iter().collect::<Vec<_>>(),
            [&String::from_utf8(scope.clone()).unwrap()]
        );
        assert!(!eligible.files.contains_key("dir/uncertain.txt"));
        assert_eq!(
            eligible.files.contains_key("dir-sibling"),
            !scope.is_empty()
        );
        reason(&eligible, "stager-skipped", Reason::TooLarge);
    }
    let omitted = Omissions {
        omissions: vec![Omission {
            path: b"bad-\xff".to_vec(),
            kind: OmissionKind::TooLarge,
        }],
        overflow_scope: None,
    };
    let tip = fx.version(tree, &[], Some(&omitted));
    assert!(matches!(collect(&read, tip, 5_000_000), Err(Park::Name(name)) if name == b"bad-\xff"));
}

#[test]
fn l3_c2a_eligibility_only_offers_complete_trees() {
    let fx = Fixture::new();
    let tree = fx.project_tree(&[(b"missing", 0o040000, Oid::ZERO_SHA1)]);
    let tip = fx.version(tree, &[], Some(&Omissions::default()));
    let read = reader(&fx, None, true);
    assert!(matches!(
        collect(&read, tip, 5_000_000),
        Err(Park::Unreadable)
    ));
    assert!(
        Eligibility::new(scan(&read, tip).unwrap(), 5_000_000)
            .unwrap()
            .finish()
            .is_none()
    );
}

#[test]
fn storyboard_sketch_and_onedrive_copy_eligibility() {
    let fx = Fixture::new();
    let sk_id = "sk-0123456789ab";
    let sk_other = "sk-fedcba987654";
    let make_sketch = |id: &str| {
        format!(
            "{{\"v\":1,\"id\":\"{id}\",\"kind\":\"page\",\"aspect\":\"manga_b5\",\"vb\":[1000,1414],\"underlay\":null,\"underlay_opacity\":25,\"underlay_visible\":true,\"underlay_rev\":0,\"layers\":{{\"rough\":{{\"visible\":true,\"opacity\":70}},\"ink\":{{\"visible\":true,\"opacity\":100}}}},\"strokes\":[],\"frames\":[],\"tombstones\":[]}}\n"
        )
        .into_bytes()
    };
    let blob_a = fx.blob(&make_sketch(sk_id));
    let blob_other = fx.blob(&make_sketch(sk_other));
    let roughs = fx.raw_tree(&[
        (b"sk-0123456789ab.ksketch.json", 0o100644, blob_a),
        (b"sk-0123456789ab.ksketch-DESKTOP.json", 0o100644, blob_a),
        (
            b"sk-0123456789ab.ksketch-OTHERPC.json",
            0o100644,
            blob_other,
        ),
    ]);
    let assets = fx.raw_tree(&[(b"roughs", 0o040000, roughs)]);
    let tree = fx.project_tree(&[(b"_assets", 0o040000, assets)]);
    let tip = fx.version(tree, &[], Some(&Omissions::default()));
    let read = reader(&fx, None, true);
    let eligible = collect(&read, tip, 5_000_000).unwrap();
    assert!(
        eligible
            .files
            .contains_key("_assets/roughs/sk-0123456789ab.ksketch.json")
    );
    assert!(
        !eligible
            .files
            .contains_key("_assets/roughs/sk-0123456789ab.ksketch-DESKTOP.json"),
        "OneDrive copy with matching JSON id must be excluded"
    );
    assert!(
        eligible
            .files
            .contains_key("_assets/roughs/sk-0123456789ab.ksketch-OTHERPC.json"),
        "file with differing JSON id is not a OneDrive conflict copy"
    );
}
