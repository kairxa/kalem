use kalem_sync_engine::hist::{Manifest, Materialized};
use serde_json::json;

use super::book::{edit, publisher, settle, writer};
use super::capacity::account_view;
use super::growth::{Novel, Reads, live_counts, publish, verify_meter};
use super::*;

const SCENES: usize = 60;
const ROUNDS: usize = 51;
const METER_HOLD: u64 = 2000;
const IDS: [&str; 3] = ["abcdefgh", "dccccccc", "deeeeeee"];

struct Device {
    rig: Publisher,
    novel: Novel,
    previous: Option<Oid>,
    base: Option<Materialized>,
    checkpoints: usize,
}

pub(super) fn signed_in(fx: &Fx, device: &str) -> Publisher {
    let SigninOut::SignedIn(signed, _) = fx.signin_here(Fx::LOGIN, &fx.auth, None) else {
        panic!("another device signs in");
    };
    publisher(fx, &fx.vault, device, signed.token.expose())
}

fn turn_edits(novel: &Novel, turn: usize) -> Vec<(usize, Vec<u8>)> {
    if turn == 0 {
        return (0..SCENES)
            .map(|scene| (scene, novel.draft(1667, 19 + scene as u64 * 9173)))
            .collect();
    }
    let count = if turn.is_multiple_of(4) { 3 } else { 1 };
    let mut edits: Vec<_> = (0..count)
        .map(|index| {
            let scene = (turn * 13 + index) % SCENES;
            let draft = novel.draft(140 + index * 40, (turn * 2227 + index * 103) as u64);
            (scene, draft)
        })
        .collect();
    if turn.is_multiple_of(10) {
        let scene = novel.scenes.len();
        edits.push((scene, novel.draft(600, scene as u64 * 1907)));
    }
    edits
}

pub(super) fn receive(rig: &mut Publisher, expected: &[(String, Vec<u8>)]) -> Reads {
    use kalem_sync_engine::engine::Event;
    let mut reads = Reads::default();
    rig.engine.event(rig.now, Event::RemoteMoved);
    rig.now = Millis::from_u64(rig.now.as_u64() + 1200);
    for _ in 0..8192 {
        let wait = rig.step_with(|remote, op| {
            let response = remote.exec_proven(&op);
            reads.note(&op, &response.result);
            response
        });
        let arrived = expected
            .iter()
            .all(|(path, bytes)| rig.local.get(path) == Some(bytes.as_slice()));
        match wait {
            Some(_) if arrived && !rig.engine.local_pending() => return reads,
            Some(Some(at)) if at > rig.now => rig.now = at,
            Some(_) => rig.now = Millis::from_u64(rig.now.as_u64() + 1000),
            None => {}
        }
    }
    panic!("live Sync did not deliver the other device's edits")
}

fn run(devices: usize) {
    let Some(fx) =
        Fx::setup(json!({"meters": {"writes": {"hold": METER_HOLD, "refillPerDay": 0}}}))
    else {
        return;
    };
    let keys = Publisher::keys(&fx);
    let mut fleet: Vec<Device> = IDS[..devices]
        .iter()
        .enumerate()
        .map(|(index, id)| Device {
            rig: if index == 0 {
                writer(&fx)
            } else {
                signed_in(&fx, id)
            },
            novel: Novel::new(),
            previous: None,
            base: None,
            checkpoints: 0,
        })
        .collect();
    for device in &mut fleet {
        settle(&mut device.rig);
    }
    let mut before = account_view(&fx).usage;
    let mut meter_spent = 1;
    for turn in 0..ROUNDS * devices {
        let author = turn % devices;
        let edits = turn_edits(&fleet[author].novel, turn);
        let mut written = Vec::new();
        for (index, device) in fleet.iter_mut().enumerate() {
            for (scene, draft) in &edits {
                let path = device.novel.mirror_scene(*scene, draft);
                if index == author {
                    edit(&mut device.rig, &path, &device.novel.scenes[*scene]);
                    written.push((path, device.novel.scenes[*scene].clone()));
                }
            }
        }
        let (live, creates, replaces, _) = live_counts(&fx, &mut fleet[author].rig);
        assert_eq!(live.objects - before.objects, creates as u64);
        meter_spent += (creates + replaces) as u64;
        let mut delivered = Reads::default();
        for (index, device) in fleet.iter_mut().enumerate() {
            if index != author {
                let reads = receive(&mut device.rig, &written);
                for class in 0..3 {
                    delivered.full[class] += reads.full[class];
                    delivered.full_bytes[class] += reads.full_bytes[class];
                }
                delivered.listings += reads.listings;
            }
        }

        let device = &mut fleet[author];
        let oid = device.novel.book.checkpoint(&device.novel.files);
        let queue = device.novel.book.discover(device.previous);
        assert_eq!(queue.len(), 1);
        device.previous = Some(oid);
        device.checkpoints += 1;
        let publication = publish(&mut device.rig, &device.novel.book.reader(), queue[0]);
        meter_spent += publication.meter;
        let after = account_view(&fx).usage;
        assert_eq!(after.bytes - live.bytes, publication.bytes);
        assert_eq!(after.objects - live.objects, publication.puts);
        let (key, wire) = publication.appended.unwrap();
        let manifest = Manifest::open(&keys, &key, &wire).unwrap();
        let cut = manifest.materialize(device.base.as_ref()).unwrap();
        assert_eq!(cut.archive().len(), device.novel.files.len() + 1);
        assert_eq!(cut.witnesses().len(), device.novel.scenes.len());
        println!(
            "L5 multi devices={devices} device={author} cp={} full={} history_bytes={} history_slots={} history_existing={} manifest_bytes={} history_meter={} {} live_bytes={} live_slots={} live_creates={creates} live_replaces={replaces} delivered {} held={}",
            device.checkpoints,
            cut.meta().full,
            publication.bytes,
            publication.puts,
            publication.preconditions,
            wire.len(),
            publication.meter,
            publication.reads.line(),
            live.bytes as i64 - before.bytes as i64,
            live.objects - before.objects,
            delivered.line(),
            after.held,
        );
        device.base = Some(cut);
        before = after;
    }
    for device in &fleet {
        assert_eq!(device.checkpoints, ROUNDS);
    }
    verify_meter(&fx, &format!("multi-{devices}"), meter_spent, METER_HOLD);
}

#[test]
fn l5_multi_device_capture_measures_history_per_device_and_total() {
    for devices in [2, 3] {
        run(devices);
    }
}
