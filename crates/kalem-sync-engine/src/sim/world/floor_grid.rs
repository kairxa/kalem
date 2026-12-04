use super::{World, pool_ident, pool_path};
use crate::crypto::ids::decode_id;
use crate::engine::{Event, Io, Step};
use crate::local::Hint;
use crate::model::{Ident, IdentOf, Key, Stamp};
use crate::remote::{RemoteExec, RemoteOp, Reply};
use crate::strict::INT_MAX;
use crate::vault::Opened;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FloorGate {
    Apply,
    Write,
    Adopt,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct FloorCounts {
    pub concealed: u64,
    pub hidden: u64,
    pub rolled_back: u64,
    pub guarded_joins: u64,
    pub counter_jumps: u64,
}

impl FloorCounts {
    pub(super) fn active(&self) -> bool {
        self.concealed + self.hidden + self.rolled_back + self.counter_jumps > 0
    }
}

impl World {
    #[must_use]
    pub fn floor_counts(&self) -> FloorCounts {
        self.floor_counts
    }

    fn floor_key(&self, file: u8) -> Key {
        self.keys.key_of(
            &pool_path(file),
            &IdentOf::Id(Ident::parse(&pool_ident(file)).expect("pool id")),
        )
    }

    fn live_stamp(&mut self, key: &Key) -> Stamp {
        let Ok(Reply::Object { body, .. }) = self.remote.exec(&RemoteOp::Get { key: key.clone() })
        else {
            panic!(
                "FloorGrid seed {} op {}: no live fixture row",
                self.seed, self.op
            );
        };
        let Ok(Opened::File(file)) = crate::vault::open(&self.keys, key, body.bytes()) else {
            panic!("FloorGrid fixture row must open as a file");
        };
        file.meta.stamp
    }

    fn publish_floor_witness(&mut self, key: &Key, stamp: Stamp) {
        let id = decode_id(key.id()).expect("file key");
        let counter = self.op as u64 + 1;
        let author = self.devices[1].engine.state().device.clone();
        let head =
            crate::sim::fixture_history_key(&author, counter).expect("FloorGrid History key");
        self.floor_witnesses.insert(id, stamp);
        let bytes = self.seal_manifest(&head, true, None, self.floor_witnesses.clone(), false);
        let wire = Key::parse_remote(&head.wire_key()).expect("canonical History key");
        self.remote.plant_history(&wire, bytes);
        self.ping_pass();
    }

    fn restore_vault(
        &mut self,
        image: &crate::remote::mem::RemoteSnapshot,
        from: usize,
        prefix: &str,
    ) {
        let to = self.remote.write_log().len();
        self.remote.restore_to(image, prefix);
        self.restores.push(super::RestoreSeen {
            op: self.op,
            from,
            to,
        });
    }

    fn refresh_floor_device(&mut self, dev: usize) {
        let at = self.dev_at(dev);
        self.devices[dev].engine.event(at, Event::Hint(Hint::Retry));
    }

    fn edit_floor_row(&mut self, file: u8) {
        self.edit_pool(0, file, true);
        self.advance(61_000);
    }

    fn ready_floor_writer(&mut self) {
        self.refresh_floor_device(0);
        self.advance(61_000);
        let mut asking = false;
        for _ in 0..4 {
            asking = matches!(self.drive(0), Step::Ask(_));
            if !asking {
                break;
            }
            if !self.answer_standing(0) {
                break;
            }
            asking = false;
        }
        let status = self.devices[0].engine.status(&self.gov);
        let paused = status.relist_paused || status.epoch_held;
        assert!(
            !asking && !paused,
            "FloorGrid seed {} op {}: device 0 is not ready before the restore (asking={asking}, relist_paused={}, epoch_held={})",
            self.seed,
            self.op,
            status.relist_paused,
            status.epoch_held,
        );
    }

    pub(super) fn floor_mid_round(&mut self, file: u8, gate: FloorGate) {
        let key = self.floor_key(file);
        let previous = self.live_stamp(&key);
        let mut witness = previous.clone();
        witness.counter = self
            .devices
            .iter()
            .map(|dev| dev.engine.state().lamport)
            .max()
            .unwrap()
            .max(previous.counter)
            + 16;
        self.edit_floor_row(file);
        let dev = if gate == FloorGate::Apply {
            self.drive(0);
            self.refresh_floor_device(1);
            1
        } else {
            0
        };
        let prior = (gate == FloorGate::Adopt).then(|| {
            (
                self.remote.snapshot_objects(),
                self.remote.write_log().len(),
            )
        });
        for _ in 0..200 {
            let step = self.poll_step(dev);
            let boundary = match gate {
                FloorGate::Apply => {
                    matches!(step, Step::Persist { .. })
                        && self.devices[dev].engine.sim_before_apply()
                }
                FloorGate::Write | FloorGate::Adopt => matches!(&step,
                    Step::Io(Io::Remote(RemoteOp::Put { key: target, .. })) if target == &key),
            };
            if boundary {
                match gate {
                    FloorGate::Apply => {
                        self.devices[dev].engine.sim_observe_live(&key, &witness);
                        self.run_staged(dev, step);
                    }
                    FloorGate::Write => {
                        self.devices[dev].engine.sim_cancel_staged_put();
                        self.devices[dev].engine.sim_observe_live(&key, &witness);
                    }
                    FloorGate::Adopt => {
                        self.floor_on_put_reply = Some((dev, key.clone(), witness.clone()));
                        self.run_staged(dev, step);
                        assert!(self.floor_on_put_reply.is_none());
                        let (image, from) = prior.as_ref().unwrap();
                        self.restore_vault(image, *from, "adopt");
                    }
                }
                if gate != FloorGate::Adopt {
                    self.step(dev);
                }
                break;
            }
            if self.run_staged(dev, step).is_some() {
                break;
            }
        }
        assert!(self.live_stamp(&key) < witness);
        self.publish_floor_witness(&key, witness);
        self.floor_counts.concealed += 1;
    }

    pub(super) fn floor_hide(&mut self, file: u8) {
        let key = self.floor_key(file);
        let witness = self.live_stamp(&key);
        self.remote.set_hidden(&key, true);
        self.remote.expire_cursors();
        self.publish_floor_witness(&key, witness);
        self.floor_counts.hidden += 1;
    }

    pub(super) fn floor_restore(&mut self, file: u8) {
        let key = self.floor_key(file);
        self.ready_floor_writer();
        let before = self.live_stamp(&key);
        let snapshot = self.remote.snapshot_objects();
        let from = self.remote.write_log().len();
        self.edit_floor_row(file);
        self.drive(0);
        let witness = self.live_stamp(&key);
        assert!(witness > before);
        self.restore_vault(&snapshot, from, "floor");
        assert!(
            self.live_stamp(&key) == before,
            "restore must serve the previous stamp"
        );
        self.publish_floor_witness(&key, witness);
        self.floor_counts.rolled_back += 1;
    }

    pub(super) fn floor_jump(&mut self, file: u8) {
        let key = self.floor_key(file);
        let mut stamp = self.live_stamp(&key);
        assert!(stamp.counter < INT_MAX - 1024);
        stamp.counter = INT_MAX - 1024;
        self.publish_floor_witness(&key, stamp);
        self.floor_counts.counter_jumps += 1;
    }
}
