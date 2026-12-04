use super::eligibility_tests::collect;
use super::fixtures::{Expected, Inventory};
use super::reader::Park;
use super::reader_tests::reader;

#[test]
fn l3_c2a_inventory_authored_git_oids_cover_the_grid_cases() {
    let inventory = Inventory::build();
    let found: Vec<_> = inventory.cases.iter().map(|case| case.label).collect();
    assert_eq!(
        found,
        [
            "onedrive-pair",
            "raw-portable",
            "raw-invalid",
            "modes",
            "omission-overflow",
            "large-removal-base",
            "churn-skip",
            "large-removal-tip",
            "confirmation-49",
            "confirmation-50",
            "confirmation-51",
        ]
    );
    let mut cadence = Vec::new();
    for case in &inventory.cases {
        let fixture = &inventory.fixture;
        let commit = fixture.repo.find_commit(case.commit).unwrap();
        assert_eq!(commit.tree_id(), case.tree, "{}", case.label);
        assert_eq!(commit.parent_id(0).ok(), case.start, "{}", case.label);
        let reader = reader(fixture, case.start, true);
        let result = collect(&reader, case.commit, 5_000_000);
        match case.expected {
            Expected::ParkRaw(raw) => {
                assert!(
                    matches!(result, Err(Park::Name(name)) if name == raw),
                    "{}",
                    case.label
                );
            }
            Expected::Archive { rows, sample } => {
                let archive = result.unwrap();
                assert_eq!(archive.files.len(), rows, "{}", case.label);
                if let Some((path, bytes)) = sample {
                    assert_eq!(archive.blob(path).unwrap(), bytes, "{}", case.label);
                }
                if case.label == "omission-overflow" {
                    assert_eq!(archive.coverage.omitted.len(), 128);
                    assert!(archive.coverage.unknown.contains("uncertain"));
                }
            }
            Expected::Confirmation { count, full } => {
                assert_eq!(result.unwrap().files.len(), 1);
                cadence.push((count, full));
            }
        }
        let start = case
            .start
            .map_or_else(|| String::from("-"), |oid| oid.to_string());
        println!(
            "OID\t{}\t{}\t{}\t{}",
            case.label, start, case.commit, case.tree
        );
    }
    assert_eq!(cadence, [(49, false), (50, true), (51, false)]);
}

#[test]
fn l3_c2b_writer_materializes_authored_git_oids_in_the_oracle() {
    use std::collections::BTreeMap;

    use kalem_sync_engine::{
        crypto::{envelope::Context, ids::bid},
        engine::history_write::next_history_key,
        hist::{
            ArchiveRow, HistoryCut, HistoryPublication, HistoryServiceLimits, HistoryWrite,
            prepare_history,
        },
        model::{DeviceId, IdentOf, Key},
        sim::oracle::history::decode,
    };

    let inventory = Inventory::build();
    let fixture = &inventory.fixture;
    std::fs::create_dir_all(fixture.root().join("manuscript")).unwrap();
    std::fs::write(
        fixture.root().join("manuscript/scene.md"),
        b"unsigned worktree edit",
    )
    .unwrap();
    for case in &inventory.cases {
        if matches!(case.expected, Expected::Archive { .. }) {
            fixture
                .repo
                .reference(
                    &format!("refs/heads/{}", case.label),
                    case.commit,
                    true,
                    "fixture",
                )
                .unwrap();
        }
    }
    let packed = std::process::Command::new("git")
        .args(["repack", "-ad"])
        .current_dir(fixture.root())
        .output()
        .unwrap();
    assert!(packed.status.success(), "{packed:?}");

    let keys = crate::sync::worker_tests::test_keys("aaaaaaaaaaaaaaaaaaaaaaaaaa");
    let device = DeviceId::parse("abcdefgh").unwrap();
    let limits = HistoryServiceLimits {
        trial: true,
        single_put_max: 64 * 1024 * 1024,
    };
    let floors = BTreeMap::new();
    let mut parent = None;
    for case in &inventory.cases {
        let Expected::Archive { rows, sample } = &case.expected else {
            continue;
        };
        if case.label == "churn-skip" {
            continue;
        }
        let reader = reader(fixture, case.start, true);
        let tree = collect(&reader, case.commit, 5_000_000).unwrap();
        let mut archive = BTreeMap::new();
        for (path, entry) in &tree.files {
            let bytes = tree.blob(path).unwrap();
            let id = bid(&keys.blob, &bytes);
            let ident = match &entry.identity {
                IdentOf::Id(ident) | IdentOf::Unparseable { ident: Some(ident) } => {
                    Some(ident.clone())
                }
                _ => None,
            };
            archive.insert(
                path.clone(),
                ArchiveRow {
                    blob: Key::parse(&format!("b/{id}")).unwrap(),
                    size: entry.size,
                    live_key: Some(keys.key_of(path, &entry.identity)),
                    ident,
                },
            );
        }
        let time = u64::try_from(tree.time().seconds()).unwrap() * 1000;
        let cut = HistoryCut {
            archive,
            witnesses: BTreeMap::new(),
            coverage: tree.coverage,
        };
        let tip = if case.label == "large-removal-tip" {
            parent.as_ref()
        } else {
            None
        };
        let write = HistoryWrite {
            key: next_history_key(&device, None, tip, None).unwrap(),
            time,
            reason: "snapshot",
            title: None,
            parent: tip,
            previous: None,
            confirmed: u64::from(tip.is_some()),
            publication: if tip.is_some() {
                HistoryPublication::AfterGap
            } else {
                HistoryPublication::Continuous
            },
            floors: &floors,
            history_only_blob_sizes: &[],
            pub_id: None,
        };
        let prepared = prepare_history(&keys, &write, &cut, &limits).unwrap();
        let wire = prepared.candidate().seal(&keys).unwrap();
        let context = Context::new("hist", &keys.rpid, &write.key.wire_key());
        let decoded = decode(wire.bytes(), keys.content.expose(), &context).unwrap();
        assert!(decoded.is_full());
        let checkpoint = decoded.writer_checkpoint(None).unwrap();
        assert_eq!(checkpoint.archive.len(), *rows, "{}", case.label);
        if let Some((path, bytes)) = sample {
            assert_eq!(
                checkpoint.archive[*path][0],
                bid(&keys.blob, bytes),
                "{}",
                case.label
            );
            assert_eq!(checkpoint.archive[*path][1], bytes.len(), "{}", case.label);
        }
        match case.label {
            "onedrive-pair" => {
                assert!(
                    !checkpoint
                        .archive
                        .contains_key("manuscript/scene-LAPTOP.md")
                );
                assert_eq!(checkpoint.archive["manuscript/scene.md"][3], "a1234567");
            }
            "modes" => {
                assert_eq!(checkpoint.coverage["omitted"]["link"], "unsupported");
                assert_eq!(checkpoint.coverage["omitted"]["submodule"], "unsupported");
            }
            "omission-overflow" => {
                assert_eq!(
                    checkpoint.coverage["unknown"],
                    serde_json::json!(["uncertain"])
                );
                assert_eq!(
                    checkpoint.coverage["omitted"].as_object().unwrap().len(),
                    128
                );
            }
            "large-removal-base" => parent = Some(write.key),
            "large-removal-tip" => assert_eq!(checkpoint.identity["parent"], 1),
            _ => {}
        }
    }
}
