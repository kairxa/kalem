use std::collections::{BTreeMap, BTreeSet};

use sha2::{Digest, Sha256};

use super::DEVICE_COUNT;
use crate::crypto::envelope::Context;
use crate::hist::HistoryKey;
use crate::model::Key;
use crate::sim::oracle::history::{self, Checkpoint, Decoded};
use crate::state::HistoryState;
use crate::vault::VaultKeys;

type Segment = (HistoryKey, [u8; 32]);
type Witness = (u64, String);

#[derive(Default)]
pub(super) struct HistoryCoverage {
    segments: BTreeMap<Segment, Vec<u8>>,
    covered: [BTreeSet<Segment>; DEVICE_COUNT],
    witnesses: [BTreeMap<String, Witness>; DEVICE_COUNT],
}

impl HistoryCoverage {
    pub(super) fn observe_segment(&mut self, key: &Key, sealed: &[u8]) {
        if let Some(key) = HistoryKey::parse(key.as_str()) {
            self.segments
                .entry((key, Sha256::digest(sealed).into()))
                .or_insert_with(|| sealed.to_vec());
        }
    }

    pub(super) fn observe_heads(&mut self, dev: usize, keys: &VaultKeys, state: &HistoryState) {
        for head in state.heads.values() {
            let key = &head.evidence.key;
            let segment = (key.clone(), head.row_hash);
            if self.covered[dev].contains(&segment) {
                continue;
            }
            if let Some(checkpoint) = self.checkpoint(keys, state, segment.clone()) {
                self.covered[dev].insert(segment);
                for (id, stamp) in checkpoint.witnesses {
                    let best = self.witnesses[dev].entry(format!("f/{id}")).or_default();
                    if stamp > *best {
                        *best = stamp;
                    }
                }
            }
        }
    }

    fn checkpoint(
        &self,
        keys: &VaultKeys,
        state: &HistoryState,
        mut segment: Segment,
    ) -> Option<Checkpoint> {
        let mut chain: Vec<Decoded> = Vec::new();
        loop {
            let (key, _) = &segment;
            let sealed = self.segments.get(&segment)?;
            let ctx = Context::new("hist", &keys.rpid, &key.wire_key());
            let decoded = history::decode(sealed, keys.content.expose(), &ctx).ok()?;
            let full = decoded.is_full();
            let parent = decoded.parent();
            chain.push(decoded);
            if full {
                break;
            }
            let parent = parent.filter(|counter| *counter < key.counter())?;
            let key = crate::sim::fixture_history_key(key.device(), parent)?;
            let row = state.rows.get(&key)?;
            segment = (key, row.hash);
        }
        let mut checkpoint = None;
        for decoded in chain.into_iter().rev() {
            checkpoint = Some(decoded.checkpoint(checkpoint.as_ref()).ok()?);
        }
        checkpoint
    }

    pub(super) fn witness(&self, dev: usize, key: &Key) -> Option<Witness> {
        self.witnesses[dev].get(key.as_str()).cloned()
    }
}
