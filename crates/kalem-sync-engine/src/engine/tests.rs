use super::harness::*;
use super::{
    AbortThen, PutSlot, RangeProgress, RangeStep, Sending, UploadState, blob_key, plan_settles,
};
use crate::engine::{AskId, Binding, Choice, Engine, Refused, Step};
use crate::local::{ApplyOp, Expect, Hint, Local};
use crate::model::{Lane, Origin};
use crate::remote::mem::MemRemote;
use crate::remote::{RemoteExec, RemoteOp};
use crate::state::{Pause, PendingHold};
mod activity;
mod blob;
mod crash;
mod fetch;
mod first_sync;
mod persist;
mod push;
mod quota;
mod receipts;
mod round;
mod stops;
mod uploads;

fn drive_checking_the_lease(h: &mut Harness, a: usize) -> usize {
    let mut checked = 0;
    loop {
        let puts = h.counts[a].puts;
        match h.step(a) {
            Some(crate::engine::Step::Ask(ask)) => panic!("unexpected ask: {ask:?}"),
            Some(_) => return checked,
            None => {
                let key = h.put_keys[a].last().cloned();
                if h.counts[a].puts > puts
                    && let Some(key) = key.filter(|key| key.is_file())
                {
                    let body = h.put_bodies[a].last().expect("a body").clone();
                    let counter = match crate::vault::open(&h.keys, &key, &body).expect("opens") {
                        crate::vault::Opened::File(file) => file.meta.stamp.counter,
                        crate::vault::Opened::Tomb(tomb) => tomb.stamp.counter,
                    };
                    let (lease, floor) = (h.saved_state(a).lease, h.saved[a].1);
                    assert!(
                        lease >= counter && floor >= counter,
                        "stamp {counter} went out above the persisted lease {lease} / floor {floor}"
                    );
                    checked += 1;
                }
            }
        }
    }
}

fn reboot_at_the_lease_edge(h: &mut Harness, a: usize) -> u64 {
    let mut state = h.saved_state(a);
    state.lamport = state.lease;
    h.saved[a].0 = state.to_json().into_bytes();
    h.crash(a);
    state.lease
}

fn a_sighted_folder_clash(hosted: bool) -> (Harness, usize, &'static str) {
    let mut h = Harness::new(hosted);
    let a = h.add_device(false);
    let b = h.add_device(false);
    let path = "manuscript/_folder.yaml";
    let ka = h.key_of(path, Some("folda001"));
    let kb = h.key_of(path, Some("foldb001"));
    let loser = if ka > kb { a } else { b };
    h.settle();
    h.write(a, path, b"id: folda001\n".to_vec(), Origin::Kalem);
    h.write(b, path, b"id: foldb001\n".to_vec(), Origin::Kalem);
    h.advance(11_000);
    h.settle();
    if hosted {
        h.ping_all();
        h.advance(1_200);
    } else {
        h.advance(61_000);
    }
    h.settle();
    assert!(
        h.conflict_copies(loser).is_empty(),
        "sighted, not merged yet"
    );
    (h, loser, path)
}

fn first_sync_pair() -> (Harness, usize, Vec<u8>, Vec<u8>) {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    let theirs = scene("s1scene1", "synced body");
    h.write(a, "manuscript/a.md", theirs.clone(), Origin::Kalem);
    h.settle();
    let b = h.add_device(true);
    let ours = scene("s1scene1", "local body");
    h.write(b, "manuscript/a.md", ours.clone(), Origin::Kalem);
    h.ping(b);
    h.advance(1_200);
    let asks = h.drive_all();
    assert_eq!(asks.len(), 1, "one ask");
    match &asks[0] {
        (dev, Ask::FirstSync { n }) => {
            assert_eq!(*dev, b, "the joiner asks");
            assert_eq!(*n, 1, "one differing file");
        }
        _ => panic!("a first-sync ask, not {:?}", asks[0].1),
    }
    assert_eq!(h.counts[b].puts, 0, "nothing moves before the answer");
    (h, b, ours, theirs)
}

fn collect_batches(h: &mut Harness, dev: usize) -> Vec<crate::local::ApplyBatch> {
    let mut batches = Vec::new();
    loop {
        match h.step(dev) {
            Some(_) => break,
            None => {
                if let Some(crate::local::LocalOp::Apply(batch)) = h.last_local.take() {
                    batches.push(batch);
                }
            }
        }
    }
    batches
}

fn a_joined_download(path: &str) -> (Harness, usize, usize, crate::model::Key) {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    h.write(a, path, scene("s1scene1", "synced body"), Origin::Kalem);
    h.settle();
    let b = h.add_device(true);
    h.ping(b);
    h.advance(1_200);
    h.settle();
    let key = h.key_of(path, Some("s1scene1"));
    assert!(
        !h.devices[b].engine.first_done,
        "the joiner is still in first sync"
    );
    assert!(
        h.devices[b].engine.first_sync_settled.contains(&key),
        "the download stands covered"
    );
    (h, a, b, key)
}

fn first_pause_n(h: &Harness, dev: usize) -> Option<u64> {
    match h.devices[dev].engine.state().pause {
        Some(Pause::FirstSync { n }) => Some(n),
        _ => None,
    }
}

fn drive_a_round(h: &mut Harness, dev: usize) {
    let scans = h.counts[dev].scans;
    for _ in 0..4 {
        h.drive(dev);
        if h.counts[dev].scans > scans {
            return;
        }
    }
    panic!("no round ran");
}

fn step_within(h: &mut Harness, dev: usize, budget: usize) -> Step {
    for _ in 0..budget {
        if let Some(terminal) = h.step(dev) {
            return terminal;
        }
    }
    panic!("the drive runs past {budget} steps");
}

fn a_download_landing(path: &str) -> (Harness, usize, crate::model::Key) {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    h.write(a, path, scene("s1scene1", "synced body"), Origin::Kalem);
    h.settle();
    let b = h.add_device(true);
    h.ping(b);
    h.advance(1_200);
    let landed = |h: &Harness| {
        h.devices[b]
            .engine
            .state()
            .entries
            .values()
            .any(|entry| entry.path == path)
    };
    for _ in 0..2000 {
        if landed(&h) {
            break;
        }
        assert!(h.step(b).is_none(), "an effect runs before any terminal");
    }
    assert!(landed(&h), "the download lands");
    let key = h.key_of(path, Some("s1scene1"));
    (h, b, key)
}

fn bulk_pair() -> (Harness, usize, String) {
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    for n in 0..6 {
        h.write(
            a,
            &format!("manuscript/f{n}.md"),
            scene(&format!("s1f{n}"), "body"),
            Origin::Kalem,
        );
    }
    h.advance(10_000);
    h.settle();
    assert_eq!(h.counts[a].puts, 6, "six files upload");
    for n in 0..5 {
        h.delete(a, &format!("manuscript/f{n}.md"), Origin::Kalem);
    }
    h.advance(10_000);
    assert!(h.drive_all().is_empty(), "vanishes defer one scan");
    let asks = h.drive_all();
    assert_eq!(asks.len(), 1, "one ask");
    match &asks[0] {
        (dev, Ask::BulkDelete { n }) => {
            assert_eq!(*dev, a, "the deleter asks");
            assert_eq!(*n, 5, "five files counted");
        }
        _ => panic!("a bulk ask, not {:?}", asks[0].1),
    }
    assert_eq!(h.counts[a].puts, 6, "nothing moves before the answer");
    (h, a, "manuscript/f5.md".to_owned())
}

fn other_edit(h: &mut Harness, dev: usize, path: &str, bytes: Vec<u8>) {
    h.write(dev, path, bytes, Origin::Other);
    h.advance(300);
    h.poll(dev);
    h.advance(10_000);
    h.settle();
}

fn plant_foreign(h: &mut Harness, key: &crate::model::Key, path: &str, body: Vec<u8>) {
    use crate::remote::{Cond, Prefix, RemoteOp, Reply};
    let listed = h.remote.exec(&RemoteOp::List {
        prefix: Prefix::F,
        after: None,
    });
    let Ok(Reply::Listed { items, .. }) = listed else {
        panic!("the listing lists");
    };
    let current = items
        .iter()
        .find(|item| &item.key == key)
        .expect("the key lists")
        .version
        .clone();
    let meta = crate::meta::FileMeta {
        path: path.to_owned(),
        stamp: crate::model::Stamp {
            counter: 1,
            device: device("dbbbbbbb"),
        },
        base: None,
        size: body.len() as u64,
        blake3: crate::model::B3::of(&body),
        deflate: false,
        blob: None,
        ident: crate::model::Ident::parse("s1scene1"),
        rule: crate::meta::RULE,
    };
    let sealed = crate::vault::seal_file(&h.keys, key, &meta, &body).expect("the fixture seals");
    let stored = h.remote.exec(&RemoteOp::Put {
        epoch: None,
        key: key.clone(),
        cond: Cond::IfMatch(current),
        body: sealed,
    });
    let Ok(Reply::Stored {
        version: Some(_), ..
    }) = stored
    else {
        panic!("the foreign version plants");
    };
}

fn saved_parks(h: &Harness, dev: usize) -> usize {
    if h.saved[dev].0.is_empty() {
        0
    } else {
        h.saved_state(dev).parked.len()
    }
}

fn saved_bulk_pause(h: &Harness, dev: usize) -> bool {
    if h.saved[dev].0.is_empty() {
        return false;
    }
    matches!(h.saved_state(dev).pause, Some(Pause::BulkDelete { .. }))
}

fn saved_first_pause(h: &Harness, dev: usize) -> bool {
    if h.saved[dev].0.is_empty() {
        return false;
    }
    matches!(h.saved_state(dev).pause, Some(Pause::FirstSync { .. }))
}

fn saved_noresend_pause(h: &Harness, dev: usize) -> bool {
    if h.saved[dev].0.is_empty() {
        return false;
    }
    matches!(h.saved_state(dev).pause, Some(Pause::NoResend { .. }))
}

fn a_probed_swap() -> (Harness, usize, crate::model::Key, crate::model::Key) {
    probed_swap(Harness::new(true))
}

fn probed_swap(mut h: Harness) -> (Harness, usize, crate::model::Key, crate::model::Key) {
    let a = h.add_device(false);
    h.object_max(a, Some(1_000_000));
    h.write(a, "manuscript/a.md", scene("s1scene1", "a"), Origin::Kalem);
    h.write(a, "manuscript/b.md", scene("s2scene1", "b"), Origin::Kalem);
    h.advance(10_000);
    h.settle();
    assert_eq!(h.counts[a].puts, 2, "both scenes upload");
    let ka = h.key_of("manuscript/a.md", Some("s1scene1"));
    let kb = h.key_of("manuscript/b.md", Some("s2scene1"));
    assert!(ka < kb, "a's key goes first: {ka:?} vs {kb:?}");
    h.rename(a, "manuscript/a.md", "manuscript/tmp.md", Origin::Kalem);
    h.rename(a, "manuscript/b.md", "manuscript/a.md", Origin::Kalem);
    h.rename(a, "manuscript/tmp.md", "manuscript/b.md", Origin::Kalem);
    h.advance(31_000);
    (h, a, ka, kb)
}

const E3_ACCOUNT: &str = r#"{"id":"aaaaaaaaaaaaaaaaaaaaaaaaaa","loginKind":"username","state":"trial","trialUntil":1793500000000,"paidUntil":null,"codeUntil":null,"deleteOn":1794709600000,"notice":null,"paused":[],"limits":{"days":14,"storage":100000000,"devices":3,"fileMax":5000000,"objectMax":5066813,"objects":20000,"vaults":100,"downloadFloor":300000000,"downloadPerStored":3},"usage":{"bytes":0,"held":0,"objects":0,"vaults":0,"devices":1,"downloadedToday":0,"downloadBudget":300000000}}"#;

const E3_META: &str = r#"{"api":1,"contract":"0.13","minClient":"0.2.0","blockedClients":[],"kdfFloor":{"m":65536,"t":3,"p":4},"limits":{"trial":{"days":14,"storage":100000000,"devices":3,"fileMax":5000000,"objectMax":5066813,"objects":20000,"vaults":100,"downloadFloor":300000000,"downloadPerStored":3},"paid":{"days":null,"storage":5000000000,"devices":10,"fileMax":200000000,"objectMax":200114413,"objects":200000,"vaults":1000,"downloadFloor":2000000000,"downloadPerStored":4}},"singlePutMax":67108864,"partSize":16777216,"notices":"2027-01-05.1","checkout":true,"checkoutUrl":"https://kalem.ink/sync/checkout"}"#;

fn step_until(h: &mut Harness, dev: usize, done: impl Fn(&Harness) -> bool) {
    for _ in 0..2000 {
        if done(h) {
            return;
        }
        assert!(h.step(dev).is_none(), "an effect runs before any terminal");
    }
    panic!("the condition never holds");
}

fn capped_harness(single_put_max: u64, part_size: u64) -> Harness {
    let mut h = Harness::new(true);
    h.remote.set_single_put_max(single_put_max);
    h.remote.set_part_size(part_size);
    h
}

fn settle_until(h: &mut Harness, done: impl Fn(&mut Harness) -> bool) {
    h.settle();
    for _ in 0..10 {
        if done(&mut *h) {
            return;
        }
        h.advance(60_000);
        h.settle();
    }
    assert!(done(&mut *h), "the condition holds after backoffs");
}

fn full_body(seed: u64, len: usize) -> Vec<u8> {
    let mut state = 0x9e37_79b9_7f4a_7c15u64.wrapping_add(seed.wrapping_mul(0xbf58_476d_1ce4_e5b9));
    (0..len)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % 256) as u8
        })
        .collect()
}

fn bare_engine() -> Engine {
    Engine::new(
        fresh_state("devaaaaa"),
        0,
        vault_keys(),
        Binding {
            remote_project_id: Some("p1".to_owned()),
            first_sync: true,
        },
        crate::remote::Caps {
            needs_write_epoch: false,
            changes: true,
            current_on_412: true,
            hash_in_listing: true,
            conditions: crate::remote::Conditions::Honoured,
            single_put_max: 400,
            part_size: 100,
        },
        config("1"),
    )
    .expect("the caps pass")
}

fn held_path_setup() -> (Harness, usize, usize) {
    use crate::gov::Policy;
    use crate::hosted::QuotaKind;
    let mut h = Harness::new(true);
    h.gov = crate::gov::Governor::with_policy(Policy::Hosted);
    let a = h.add_device(false);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", &"y".repeat(1000)),
        Origin::Kalem,
    );
    h.write(
        a,
        "manuscript/c.md",
        scene("s3scene3", "body"),
        Origin::Kalem,
    );
    h.advance(11_000);
    h.settle();
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", &"x".repeat(3000)),
        Origin::Kalem,
    );
    h.remote.quota_next(1, QuotaKind::Storage);
    h.advance(11_000);
    h.settle();
    let base = h.counts[a].puts;
    (h, a, base)
}
