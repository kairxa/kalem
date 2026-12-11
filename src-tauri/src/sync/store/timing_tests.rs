use kalem_sync_engine::model::{DeviceId, Stamp};

use crate::core::project::syncapply::timing_tests::{HEAVY, Mode, book, measure};
use crate::sync::{store, worker};

#[test]
#[ignore = "timing: saving 200,000 History floors keeps editor commands under 100 ms"]
fn history_large_vault_state_save() {
    let _heavy = HEAVY.lock().unwrap_or_else(|p| p.into_inner());
    let (tmp, _root, mut project, fs, writer) = book(Mode::Simulated, |_| {});
    let device = DeviceId::parse("daaaaaaa").unwrap();
    let mut state = worker::fresh_state(device.clone());
    state.history.floors = (0_u128..200_000)
        .map(|key| {
            (
                key.to_be_bytes(),
                Stamp {
                    counter: key as u64,
                    device: device.clone(),
                },
            )
        })
        .collect();
    let target = tmp.path().join("sync/account/vault.json");
    let report = measure(&mut project, &fs, &writer, |_| {
        let bytes = state.to_json();
        assert!(
            (8_500_000..8_600_000).contains(&bytes.len()),
            "encoded {} bytes",
            bytes.len()
        );
        store::write_vault(fs.as_ref(), &target, bytes.as_bytes()).expect("vault save");
    });
    assert_eq!(
        store::read_vault(fs.as_ref(), &target)
            .unwrap()
            .unwrap()
            .history
            .floors
            .len(),
        200_000
    );
    report.assert_within("History vault state save (200,000 floors)");
}
