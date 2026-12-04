use kalem_sync_engine::crypto::envelope::Context;
use kalem_sync_engine::sim::oracle::history::{self, Checkpoint, Decoded, Fault};
use serde_json::Value;

pub fn open_fixture(bytes: &[u8], key: &[u8; 32], context: &Context) -> Result<Decoded, Fault> {
    history::decode(bytes, key, context)
}

pub fn check_maps(checkpoint: &Checkpoint, expected: &Value) {
    assert_eq!(
        serde_json::to_value(&checkpoint.archive).unwrap(),
        expected["archive"]
    );
    assert_eq!(
        serde_json::to_value(&checkpoint.witnesses).unwrap(),
        expected["witnesses"]
    );
    assert_eq!(checkpoint.coverage, expected["coverage"]);
}
