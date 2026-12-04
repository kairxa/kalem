use std::collections::BTreeMap;

use super::{DEVICE_COUNT, Op, World};
use crate::crypto::envelope::{self, Context};
use crate::crypto::ids::decode_id;
use crate::engine::{Binding, Engine, Event};
use crate::hist::{ArchiveRow, Coverage, HistoryKey, ManifestMeta, ManifestPayload};
use crate::model::{Key, Stamp};
use crate::plan::Config;
use crate::remote::{Prefix, RemoteExec, RemoteOp, Reply};
use crate::sim::local::{sim_id_line, sim_scope};
use crate::sim::oracle::history;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct DamagedHeadCounts {
    pub planted: u64,
    pub damaged: u64,
    pub newer: u64,
    pub deleted: u64,
    pub repaired: u64,
    pub repaired_in_quiescence: u64,
    pub guarded_joins: u64,
}

pub(super) struct DamagedHead {
    repair_in_quiescence: bool,
    counters: [u64; DEVICE_COUNT],
    witnesses: [BTreeMap<[u8; 16], Stamp>; DEVICE_COUNT],
    faulted: [bool; DEVICE_COUNT],
    counts: DamagedHeadCounts,
}

impl DamagedHead {
    fn new(repair_in_quiescence: bool) -> Self {
        Self {
            repair_in_quiescence,
            counters: [0; DEVICE_COUNT],
            witnesses: std::array::from_fn(|_| BTreeMap::new()),
            faulted: [false; DEVICE_COUNT],
            counts: DamagedHeadCounts::default(),
        }
    }
}

fn merge_witnesses(
    into: &mut BTreeMap<[u8; 16], Stamp>,
    live: &BTreeMap<[u8; 16], Stamp>,
) -> BTreeMap<[u8; 16], Stamp> {
    let mut delta = BTreeMap::new();
    for (&id, stamp) in live {
        if into.get(&id).is_none_or(|old| stamp > old) {
            into.insert(id, stamp.clone());
            delta.insert(id, stamp.clone());
        }
    }
    delta
}

impl World {
    pub fn enable_damaged_head(&mut self, repair_in_quiescence: bool) {
        assert!(self.hosted, "DamagedHead is hosted-only");
        self.damaged_head = Some(DamagedHead::new(repair_in_quiescence));
    }

    #[must_use]
    pub fn injected_head_fault(&self) -> bool {
        self.damaged_head
            .as_ref()
            .is_some_and(|state| state.faulted.iter().any(|&faulted| faulted))
    }

    #[must_use]
    pub fn damaged_head_counts(&self) -> DamagedHeadCounts {
        self.damaged_head
            .as_ref()
            .map_or_default(|state| state.counts)
    }

    pub(super) fn apply_damaged_head_op(&mut self, op: Op) {
        let device = |dev: u8| usize::from(dev) % DEVICE_COUNT;
        match op {
            Op::PlantWitnessedHistory { dev, size_class } => {
                self.plant_witnessed_history(device(dev), size_class);
            }
            Op::DamageHead { dev } => self.damage_head(device(dev)),
            Op::NewerHead { dev } => self.newer_head(device(dev)),
            Op::DeleteHead { dev } => self.delete_head(device(dev)),
            Op::RepairHead { dev } => self.repair_head(device(dev), false),
            Op::JoinGuarded => self.join_guarded(),
            _ => unreachable!("only damaged-head ops reach this dispatcher"),
        }
    }

    pub(super) fn heal_damaged_head(&mut self) {
        let should_repair = self
            .damaged_head
            .as_ref()
            .is_some_and(|state| state.repair_in_quiescence);
        if !should_repair {
            return;
        }
        for dev in 0..DEVICE_COUNT {
            if self
                .damaged_head
                .as_ref()
                .is_some_and(|state| state.faulted[dev])
            {
                self.repair_head(dev, true);
            }
        }
    }

    pub fn join_guarded(&mut self) {
        if self.devices[2].joined {
            return;
        }
        let caps = self.remote.caps();
        let bind = Binding {
            remote_project_id: Some("p1".to_owned()),
            first_sync: true,
        };
        let app = self.devices[2].app.clone();
        let config = Config::new(
            1,
            app,
            sim_scope,
            sim_id_line,
            super::BLOB_THRESHOLD,
            self.devices[2].object_max,
        );
        let state = super::fresh_state_for(&self.devices[2].engine.state().device);
        let mut engine = Engine::new(state, 0, self.vault_keys(), bind, caps, config)
            .expect("the sim caps honour conditions");
        engine.offer_guarded_install();
        self.devices[2].engine = engine;
        self.devices[2].joined = true;
        if self.floor_counts.active() {
            self.floor_counts.guarded_joins += 1;
        }
        self.devices[2].first_sync = true;
        self.start_hosted_first_sync(2);
        if let Some(state) = &mut self.damaged_head {
            state.counts.guarded_joins += 1;
        }
        let max = self.devices[2].object_max;
        let at = self.dev_at(2);
        self.devices[2]
            .engine
            .event(at, Event::ObjectMaxChanged { max });
    }

    fn remote_honest_witnesses(&mut self) -> BTreeMap<[u8; 16], Stamp> {
        let mut out = BTreeMap::new();
        let mut after = None;
        loop {
            let page = self.remote.exec(&RemoteOp::List {
                prefix: Prefix::F,
                after,
            });
            let Ok(Reply::Listed { items, next, .. }) = page else {
                break;
            };
            for listed in items {
                let Some(id) = decode_id(listed.key.id()) else {
                    continue;
                };
                let get = self.remote.exec(&RemoteOp::Get {
                    key: listed.key.clone(),
                });
                let Ok(Reply::Object { body, .. }) = get else {
                    continue;
                };
                let stamp = match crate::vault::open(&self.keys, &listed.key, body.bytes()) {
                    Ok(crate::vault::Opened::File(file)) => file.meta.stamp,
                    Ok(crate::vault::Opened::Tomb(tomb)) => tomb.stamp,
                    Err(_) => continue,
                };
                out.insert(id, stamp);
            }
            match next {
                Some(key) => after = Some(key),
                None => break,
            }
        }
        out
    }

    pub(super) fn seal_manifest(
        &self,
        key: &HistoryKey,
        full: bool,
        parent: Option<u64>,
        observations: BTreeMap<[u8; 16], Stamp>,
        with_archive: bool,
    ) -> Vec<u8> {
        let meta = ManifestMeta {
            key: key.clone(),
            time: self.now,
            reason: "snapshot".into(),
            title: None,
            full,
            parent,
            deflate: false,
            tx_id: u128::from(key.counter()).to_le_bytes(),
            pub_id: None,
        };
        let mut files = BTreeMap::new();
        if with_archive {
            files.insert(
                format!("notes/Archive {}.md", key.counter()),
                ArchiveRow {
                    blob: Key::parse("b/aaaaaaaaaaaaaaaaaaaaaaaaaa").unwrap(),
                    size: 64,
                    live_key: None,
                    ident: None,
                },
            );
        }
        let payload = ManifestPayload {
            files,
            removed: Default::default(),
            observations,
            coverage: Coverage {
                file_max: 5_000_000,
                omitted: Default::default(),
                unknown: Default::default(),
            },
        };
        let wire = key.wire_key();
        envelope::seal(
            self.keys.content.expose(),
            &Context::new("hist", &self.keys.rpid, &wire),
            &meta.canonical_json(),
            &payload.canonical_json(),
        )
        .expect("seal simulator witnessed History")
    }

    fn plant_witnessed_history(&mut self, dev: usize, size_class: u8) {
        if self.damaged_head.is_none() || !self.devices[dev].joined {
            return;
        }
        if self.damaged_head.as_ref().unwrap().faulted[dev] {
            return;
        }
        let live = self.remote_honest_witnesses();
        let device = self.devices[dev].engine.state().device.clone();
        let class = size_class % 3;
        let prev_counter = self.damaged_head.as_ref().unwrap().counters[dev];
        let mut joined = self.damaged_head.as_ref().unwrap().witnesses[dev].clone();
        let delta_obs = merge_witnesses(&mut joined, &live);

        if class == 2 && prev_counter > 0 {
            let counter = prev_counter + 1;
            let key = crate::sim::fixture_history_key(&device, counter).expect("sim History key");
            let bytes = self.seal_manifest(&key, false, Some(prev_counter), delta_obs, true);
            let wire_key = Key::parse_remote(&key.wire_key()).expect("canonical History key");
            self.remote.plant_history(&wire_key, bytes);
            let state = self.damaged_head.as_mut().unwrap();
            state.counters[dev] = counter;
            state.witnesses[dev] = joined;
            state.counts.planted += 1;
        } else {
            let counter = prev_counter + 1;
            let parent = (prev_counter > 0).then_some(prev_counter);
            let key = crate::sim::fixture_history_key(&device, counter).expect("sim History key");
            let bytes = self.seal_manifest(&key, true, parent, joined.clone(), class == 1);
            let wire_key = Key::parse_remote(&key.wire_key()).expect("canonical History key");
            self.remote.plant_history(&wire_key, bytes);
            let mut tip = counter;
            if class == 2 {
                tip += 1;
                let delta_key =
                    crate::sim::fixture_history_key(&device, tip).expect("sim History key");
                let delta_bytes =
                    self.seal_manifest(&delta_key, false, Some(counter), BTreeMap::new(), true);
                let delta_wire =
                    Key::parse_remote(&delta_key.wire_key()).expect("canonical History key");
                self.remote.plant_history(&delta_wire, delta_bytes);
            }
            let state = self.damaged_head.as_mut().unwrap();
            state.counters[dev] = tip;
            state.witnesses[dev] = joined;
            state.counts.planted += 1;
        }
        self.ping_pass();
    }

    fn damage_head(&mut self, dev: usize) {
        if self.damaged_head.is_none() || !self.devices[dev].joined {
            return;
        }
        let device = self.devices[dev].engine.state().device.clone();
        let prev = self.damaged_head.as_ref().unwrap().counters[dev];
        let counter = prev + 1;
        let parent = (prev > 0).then_some(prev);
        let key = crate::sim::fixture_history_key(&device, counter).expect("sim History key");
        let obs = self.damaged_head.as_ref().unwrap().witnesses[dev].clone();
        let bytes = self.seal_manifest(&key, true, parent, obs, false);
        let wire_key = Key::parse_remote(&key.wire_key()).expect("canonical History key");
        self.remote.plant_history(&wire_key, bytes);
        self.remote.corrupt_at_rest(&wire_key);
        let state = self.damaged_head.as_mut().unwrap();
        state.counters[dev] = counter;
        state.faulted[dev] = true;
        state.counts.damaged += 1;
        self.ping_pass();
    }

    fn newer_head(&mut self, dev: usize) {
        if self.damaged_head.is_none() || !self.devices[dev].joined {
            return;
        }
        let device = self.devices[dev].engine.state().device.clone();
        let prev = self.damaged_head.as_ref().unwrap().counters[dev];
        let counter = prev + 1;
        let parent = (prev > 0).then_some(prev);
        let key = crate::sim::fixture_history_key(&device, counter).expect("sim History key");
        let obs = self.damaged_head.as_ref().unwrap().witnesses[dev].clone();
        let valid = self.seal_manifest(&key, true, parent, obs, false);
        let wire = key.wire_key();
        let ctx = Context::new("hist", &self.keys.rpid, &wire);
        let opened = envelope::open(&valid, self.keys.content.expose(), &ctx)
            .expect("valid simulator History opens");
        let mut meta: serde_json::Value =
            serde_json::from_slice(&opened.meta).expect("valid History meta JSON");
        meta["v"] = serde_json::json!(3);
        let meta = serde_json::to_vec(&meta).expect("encode v3 meta");
        let mut plain = u32::try_from(meta.len())
            .expect("meta len fits u32")
            .to_be_bytes()
            .to_vec();
        plain.extend_from_slice(&meta);
        plain.extend_from_slice(&opened.payload);
        let mut prefix = [0u8; envelope::PREFIX_LEN];
        prefix[..8].copy_from_slice(&counter.to_le_bytes());
        prefix[8] = dev as u8;
        prefix[9] = 0x5d;
        let sealed = envelope::seal_p(self.keys.content.expose(), &prefix, &ctx, &plain)
            .expect("seal future-format History head");
        let wire_key = Key::parse_remote(&wire).expect("canonical History key");
        self.remote.plant_history(&wire_key, sealed);
        let state = self.damaged_head.as_mut().unwrap();
        state.counters[dev] = counter;
        state.faulted[dev] = true;
        state.counts.newer += 1;
        self.ping_pass();
    }

    fn delete_head(&mut self, dev: usize) {
        if self.damaged_head.is_none() || !self.devices[dev].joined {
            return;
        }
        if self.damaged_head.as_ref().unwrap().counters[dev] == 0 {
            self.plant_witnessed_history(dev, 0);
        }
        let device = self.devices[dev].engine.state().device.clone();
        let parent_counter = self.damaged_head.as_ref().unwrap().counters[dev];
        let delta_counter = parent_counter + 1;
        let delta_key =
            crate::sim::fixture_history_key(&device, delta_counter).expect("sim History key");
        let delta_bytes = self.seal_manifest(
            &delta_key,
            false,
            Some(parent_counter),
            BTreeMap::new(),
            false,
        );
        let delta_wire = Key::parse_remote(&delta_key.wire_key()).expect("canonical History key");
        self.remote.plant_history(&delta_wire, delta_bytes);
        let parent_key =
            crate::sim::fixture_history_key(&device, parent_counter).expect("sim History key");
        let parent_wire = Key::parse_remote(&parent_key.wire_key()).expect("canonical History key");
        self.remote.server_delete(&parent_wire);
        let state = self.damaged_head.as_mut().unwrap();
        state.counters[dev] = delta_counter;
        state.faulted[dev] = true;
        state.counts.deleted += 1;
        self.ping_pass();
    }

    fn repair_head(&mut self, dev: usize, in_quiescence: bool) {
        if !self
            .damaged_head
            .as_ref()
            .is_some_and(|state| state.faulted[dev])
            || !self.devices[dev].joined
        {
            return;
        }
        let live = self.remote_honest_witnesses();
        let device = self.devices[dev].engine.state().device.clone();
        let prev = self.damaged_head.as_ref().unwrap().counters[dev];
        let counter = prev + 1;
        let parent = (prev > 0).then_some(prev);
        let mut joined = self.damaged_head.as_ref().unwrap().witnesses[dev].clone();
        merge_witnesses(&mut joined, &live);
        let key = crate::sim::fixture_history_key(&device, counter).expect("sim History key");
        let bytes = self.seal_manifest(&key, true, parent, joined.clone(), false);
        let wire_key = Key::parse_remote(&key.wire_key()).expect("canonical History key");
        self.remote.plant_history(&wire_key, bytes);
        let state = self.damaged_head.as_mut().unwrap();
        state.counters[dev] = counter;
        state.witnesses[dev] = joined;
        state.faulted[dev] = false;
        state.counts.repaired += 1;
        if in_quiescence {
            state.counts.repaired_in_quiescence += 1;
        }
        self.ping_pass();
    }

    pub(in crate::sim) fn remote_history_witnesses(&mut self) -> BTreeMap<String, (u64, String)> {
        if !self.hosted {
            return BTreeMap::new();
        }
        let mut by_device: BTreeMap<String, BTreeMap<u64, Key>> = BTreeMap::new();
        let mut after = None;
        loop {
            let page = self.remote.exec(&RemoteOp::List {
                prefix: Prefix::All,
                after,
            });
            let Ok(Reply::Listed { items, next, .. }) = page else {
                break;
            };
            for listed in items {
                if let Some(hkey) = HistoryKey::parse(listed.key.as_str()) {
                    by_device
                        .entry(hkey.device().as_str().to_owned())
                        .or_default()
                        .insert(hkey.counter(), listed.key);
                }
            }
            match next {
                Some(key) => after = Some(key),
                None => break,
            }
        }
        let mut witnesses: BTreeMap<String, (u64, String)> = BTreeMap::new();
        for by_counter in by_device.values() {
            let Some((&tip, _)) = by_counter.iter().next_back() else {
                continue;
            };
            let mut chain = Vec::new();
            let mut cursor = Some(tip);
            let mut ok = true;
            while let Some(counter) = cursor {
                let Some(wire_key) = by_counter.get(&counter) else {
                    ok = false;
                    break;
                };
                let Ok(Reply::Object { body, .. }) = self.remote.exec(&RemoteOp::Get {
                    key: wire_key.clone(),
                }) else {
                    ok = false;
                    break;
                };
                let ctx = Context::new("hist", &self.keys.rpid, wire_key.as_str());
                let Ok(decoded) = history::decode(body.bytes(), self.keys.content.expose(), &ctx)
                else {
                    ok = false;
                    break;
                };
                let full = decoded.is_full();
                let parent = decoded.parent();
                chain.push(decoded);
                if full {
                    cursor = None;
                } else {
                    cursor = parent;
                    if cursor.is_none() {
                        ok = false;
                        break;
                    }
                }
            }
            if !ok {
                continue;
            }
            let mut checkpoint = None;
            for decoded in chain.into_iter().rev() {
                match decoded.checkpoint(checkpoint.as_ref()) {
                    Ok(next) => checkpoint = Some(next),
                    Err(_) => {
                        checkpoint = None;
                        break;
                    }
                }
            }
            if let Some(cp) = checkpoint {
                for (id, stamp) in cp.witnesses {
                    let fkey = format!("f/{id}");
                    witnesses
                        .entry(fkey)
                        .and_modify(|best| {
                            if stamp.0 > best.0 || (stamp.0 == best.0 && stamp.1 > best.1) {
                                *best = stamp.clone();
                            }
                        })
                        .or_insert(stamp);
                }
            }
        }
        witnesses
    }
}
