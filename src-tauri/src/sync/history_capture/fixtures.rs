use git2::Oid;

use crate::core::git::checkpoint::{Omission, OmissionKind, Omissions, capture_fixture::Fixture};

pub(super) struct Inventory {
    pub fixture: Fixture,
    pub cases: Vec<OidCase>,
}

pub(super) struct OidCase {
    pub label: &'static str,
    pub start: Option<Oid>,
    pub commit: Oid,
    pub tree: Oid,
    pub expected: Expected,
}

pub(super) enum Expected {
    ParkRaw(&'static [u8]),
    Archive {
        rows: usize,
        sample: Option<(&'static str, &'static [u8])>,
    },
    Confirmation {
        count: usize,
        full: bool,
    },
}

pub(super) const REMOVALS: usize = 2048;
const SCENE: &[u8] = b"---\nid: a1234567\ntitle: Scene\n---\nAuthored bytes.\n";

impl Inventory {
    pub fn build() -> Self {
        let fixture = Fixture::new();
        let mut cases = provenance_cases(&fixture);
        cases.extend(churn_cases(&fixture));
        cases.extend(confirmation_cases(&fixture));
        Self { fixture, cases }
    }
}

fn provenance_cases(fixture: &Fixture) -> Vec<OidCase> {
    let text = fixture.blob(SCENE);
    let manuscript = fixture.raw_tree(&[
        (b"scene.md", 0o100644, text),
        (b"scene-LAPTOP.md", 0o100644, text),
        (b"orphan-LAPTOP.md", 0o100644, text),
    ]);
    let uncertain = fixture.raw_tree(&[(b"stale.md", 0o100644, text)]);
    let overflow = Omissions {
        omissions: (0..128)
            .map(|n| Omission {
                path: format!("uncertain/old-{n:03}.md").into_bytes(),
                kind: OmissionKind::TooLarge,
            })
            .collect(),
        overflow_scope: Some(b"uncertain".to_vec()),
    };
    let regular = Omissions::default();
    let trees = [
        (
            "onedrive-pair",
            fixture.project_tree(&[(b"manuscript", 0o040000, manuscript)]),
            &regular,
            archive(3, "manuscript/scene.md", SCENE),
        ),
        (
            "raw-portable",
            fixture.project_tree(&[("Café.md".as_bytes(), 0o100644, text)]),
            &regular,
            archive(2, "Café.md", SCENE),
        ),
        (
            "raw-invalid",
            fixture.project_tree(&[(b"invalid-\xff", 0o100644, text)]),
            &regular,
            Expected::ParkRaw(b"invalid-\xff"),
        ),
        (
            "modes",
            fixture.project_tree(&[
                (b"script.sh", 0o100755, text),
                (b"group-writable", 0o100664, text),
                (b"link", 0o120000, text),
                (b"submodule", 0o160000, Oid::ZERO_SHA1),
            ]),
            &regular,
            archive(3, "script.sh", SCENE),
        ),
        (
            "omission-overflow",
            fixture.project_tree(&[
                (b"uncertain", 0o040000, uncertain),
                (b"uncertain-neighbor.md", 0o100644, text),
            ]),
            &overflow,
            archive(2, "uncertain-neighbor.md", SCENE),
        ),
    ];
    trees
        .into_iter()
        .map(|(label, tree, omissions, expected)| {
            let commit = fixture.version(tree, &[], Some(omissions));
            OidCase {
                label,
                start: None,
                commit,
                tree,
                expected,
            }
        })
        .collect()
}

fn churn_cases(fixture: &Fixture) -> Vec<OidCase> {
    let starter = fixture.blob(b"first published text");
    let skipped = fixture.blob(b"never use an intermediate commit's bytes");
    let last = fixture.blob(b"the renamed scene at the published tip");
    let mut dense: Vec<_> = (0..REMOVALS).map(|n| format!("bulk-{n:04}.md")).collect();
    dense.push("scene.md".into());
    let dense_entries: Vec<_> = dense
        .iter()
        .map(|name| (name.as_bytes(), 0o100644, starter))
        .collect();
    let trees = [
        (
            "large-removal-base",
            fixture.project_tree(&dense_entries),
            archive(REMOVALS + 2, "scene.md", b"first published text"),
        ),
        (
            "churn-skip",
            fixture.project_tree(&[(b"scene.md", 0o100644, skipped)]),
            archive(2, "scene.md", b"never use an intermediate commit's bytes"),
        ),
        (
            "large-removal-tip",
            fixture.project_tree(&[(b"renamed.md", 0o100644, last)]),
            archive(2, "renamed.md", b"the renamed scene at the published tip"),
        ),
    ];
    let mut start = None;
    trees
        .into_iter()
        .map(|(label, tree, expected)| {
            let commit = fixture.version(tree, start.as_slice(), Some(&Omissions::default()));
            let case = OidCase {
                label,
                start,
                commit,
                tree,
                expected,
            };
            start = Some(commit);
            case
        })
        .collect()
}

fn confirmation_cases(fixture: &Fixture) -> Vec<OidCase> {
    let tree = fixture.project_tree(&[]);
    let mut start = None;
    let mut cases = Vec::new();
    for count in 1..=51 {
        let commit = fixture.version(tree, start.as_slice(), Some(&Omissions::default()));
        let label = match count {
            49 => Some("confirmation-49"),
            50 => Some("confirmation-50"),
            51 => Some("confirmation-51"),
            _ => None,
        };
        if let Some(label) = label {
            let expected = Expected::Confirmation {
                count,
                full: count == 50,
            };
            cases.push(OidCase {
                label,
                start,
                commit,
                tree,
                expected,
            });
        }
        start = Some(commit);
    }
    cases
}

fn archive(rows: usize, path: &'static str, bytes: &'static [u8]) -> Expected {
    Expected::Archive {
        rows,
        sample: Some((path, bytes)),
    }
}
