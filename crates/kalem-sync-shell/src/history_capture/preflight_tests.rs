use kalem_sync_engine::crypto::envelope::{Context, seal};
use kalem_sync_engine::hist::{
    Coverage, HISTORY_INFLATED_MAX, HISTORY_ROW_MAX, HistoryKey, ManifestMeta, ManifestPayload,
};

use kalem_sync_engine::hist::{
    CheckpointSize, HistoryServiceLimits, ManifestSize, PreflightStop, Representation, preflight,
};

fn checkpoint() -> CheckpointSize {
    let size = ManifestSize {
        inflated: 100,
        sealed: 150,
    };
    CheckpointSize {
        archive_rows: 10,
        witness_rows: 20,
        full: size,
        delta: Some(size),
        largest_history_blob: 1000,
    }
}

const TRIAL: HistoryServiceLimits = HistoryServiceLimits {
    trial: true,
    single_put_max: 64 * 1024 * 1024,
};

#[test]
fn l3_c2a_preflight_inflation_archive_and_witness_limits_are_inclusive() {
    let mut size = checkpoint();
    size.archive_rows = 200_000;
    size.witness_rows = 200_000;
    size.full.inflated = 64 * 1024 * 1024;
    assert_eq!(preflight(&size, &TRIAL), Ok(Representation::Delta));
    size.archive_rows = HISTORY_ROW_MAX + 1;
    assert_eq!(
        preflight(&size, &TRIAL),
        Err(PreflightStop::ParkArchiveRows)
    );
    size.witness_rows = HISTORY_ROW_MAX + 1;
    assert_eq!(
        preflight(&size, &TRIAL),
        Err(PreflightStop::HoldWitnessRows)
    );
    size.archive_rows = HISTORY_ROW_MAX;
    assert_eq!(
        preflight(&size, &TRIAL),
        Err(PreflightStop::HoldWitnessRows)
    );
    size.witness_rows = HISTORY_ROW_MAX;
    size.full.inflated = HISTORY_INFLATED_MAX + 1;
    assert_eq!(
        preflight(&size, &TRIAL),
        Err(PreflightStop::HoldFullInflated)
    );
}

#[test]
fn l3_c2a_preflight_sealed_plan_and_single_put_with_rewrite_room() {
    let mut size = checkpoint();
    for (limits, allowed) in [
        (TRIAL, 3_800_000),
        (
            HistoryServiceLimits {
                trial: false,
                ..TRIAL
            },
            15_938_355,
        ),
        (
            HistoryServiceLimits {
                trial: false,
                single_put_max: 1_001,
            },
            950,
        ),
        (
            HistoryServiceLimits {
                trial: true,
                single_put_max: 1_001,
            },
            950,
        ),
    ] {
        size.full.sealed = allowed;
        assert_eq!(preflight(&size, &limits), Ok(Representation::Delta));
        size.full.sealed += 1;
        assert_eq!(
            preflight(&size, &limits),
            Err(PreflightStop::HoldFullSealed)
        );
    }
}

#[test]
fn l3_c2a_preflight_large_removal_delta_falls_back_to_fitting_full() {
    let mut size = checkpoint();
    size.archive_rows = 0;
    size.full = measured_manifest(true);
    size.delta = Some(measured_manifest(false));
    let limits = HistoryServiceLimits {
        trial: true,
        single_put_max: 4_000,
    };
    assert_eq!(preflight(&size, &limits), Ok(Representation::Full));
    size.delta = Some(ManifestSize {
        inflated: HISTORY_INFLATED_MAX + 1,
        ..size.full
    });
    assert_eq!(preflight(&size, &limits), Ok(Representation::Full));
    size.delta = None;
    assert_eq!(preflight(&size, &limits), Ok(Representation::Full));
}

fn measured_manifest(full: bool) -> ManifestSize {
    let key = HistoryKey::parse("h/aaaabbbb/0000000000002").unwrap();
    let ctx = Context::new("hist", "fixture-vault", &key.wire_key());
    let meta = ManifestMeta {
        key,
        time: 123,
        reason: "snapshot".into(),
        title: None,
        parent: Some(1),
        full,
        deflate: false,
        tx_id: [37; 16],
        pub_id: None,
    };
    let payload = ManifestPayload {
        files: Default::default(),
        removed: if full {
            Default::default()
        } else {
            (0..2048)
                .map(|n| format!("manuscript/removed-scene-{n:04}.md"))
                .collect()
        },
        observations: Default::default(),
        coverage: Coverage {
            file_max: 5_000_000,
            omitted: Default::default(),
            unknown: Default::default(),
        },
    };
    let json = payload.canonical_json();
    let sealed = seal(&[9; 32], &ctx, &meta.canonical_json(), &json).unwrap();
    ManifestSize {
        inflated: json.len(),
        sealed: sealed.len(),
    }
}

#[test]
fn l3_c2a_preflight_an_oversized_full_or_blob_cannot_release_dependencies() {
    let mut size = checkpoint();
    let limits = HistoryServiceLimits {
        trial: false,
        single_put_max: 1_000,
    };
    assert_eq!(preflight(&size, &limits), Ok(Representation::Delta));
    size.full.sealed = 951;
    let mut dependencies = Vec::new();
    if preflight(&size, &limits).is_ok() {
        dependencies.push("history blob");
    }
    assert!(dependencies.is_empty());
    size.full.sealed = 950;
    size.largest_history_blob += 1;
    assert_eq!(
        preflight(&size, &limits),
        Err(PreflightStop::HoldBlobSinglePut)
    );
}
