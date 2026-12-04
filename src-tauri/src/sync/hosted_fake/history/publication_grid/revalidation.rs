use kalem_sync_engine::engine::{Binding, Engine};
use kalem_sync_engine::state::SyncState;
use serde_json::json;

use super::book::{edit, notice_edits, writer};
use super::capacity::{LEASE_FAKE, account_view};
use super::growth::{BLOB, Novel, Reads, publish};
use super::multi_device::{receive, signed_in};
use super::*;

const SCENES: usize = 60;

struct Pair {
    novels: Vec<Novel>,
    previous: Vec<Option<Oid>>,
}

impl Pair {
    fn write(&mut self, rig: &mut Publisher, author: usize, scene: usize, draft: &[u8]) {
        for (index, novel) in self.novels.iter_mut().enumerate() {
            let path = novel.mirror_scene(scene, draft);
            if index == author {
                edit(rig, &path, &novel.scenes[scene]);
            }
        }
    }

    fn paths(&self) -> Vec<(String, Vec<u8>)> {
        let novel = &self.novels[0];
        (0..novel.scenes.len())
            .map(|scene| {
                (
                    format!("manuscript/scene-{scene:03}.md"),
                    novel.scenes[scene].clone(),
                )
            })
            .collect()
    }
}

fn checkpoint(fx: &Fx, rig: &mut Publisher, pair: &mut Pair, author: usize, label: &str) -> Reads {
    let mut reads = Reads::default();
    let mut taps = 0;
    notice_edits(rig);
    for _ in 0..4096 {
        let wait = rig.step_with(|remote, op| {
            let response = remote.exec_proven(&op);
            reads.note(&op, &response.result);
            response
        });
        match wait {
            Some(Some(at)) if rig.engine.local_pending() && at > rig.now => rig.now = at,
            Some(_) if !rig.engine.local_pending() => break,
            Some(None) if rig.engine.status(&rig.gov).epoch_held && taps == 0 => {
                taps += 1;
                rig.engine.apply_retry();
            }
            _ => {}
        }
    }
    assert!(
        !rig.engine.local_pending(),
        "{label}: live edits did not settle"
    );
    let novel = &mut pair.novels[author];
    let oid = novel.book.checkpoint(&novel.files);
    let queue = novel.book.discover(pair.previous[author]);
    assert_eq!(queue.len(), 1);
    pair.previous[author] = Some(oid);
    let before = account_view(fx).usage;
    let publication = publish(rig, &novel.book.reader(), queue[0]);
    let after = account_view(fx).usage;
    assert_eq!(after.bytes - before.bytes, publication.bytes);
    let live = reads;
    for class in 0..3 {
        reads.full[class] += publication.reads.full[class];
        reads.full_bytes[class] += publication.reads.full_bytes[class];
    }
    reads.listings += publication.reads.listings;
    println!(
        "L5 revalidation {label}: retry_taps={taps} history_bytes={} history_puts={} history_existing={} history_meter={} during_live[{}] during_history[{}] total[{}]",
        publication.bytes,
        publication.puts,
        publication.preconditions,
        publication.meter,
        live.line(),
        publication.reads.line(),
        reads.line(),
    );
    reads
}

fn restart(fx: &Fx, rig: &mut Publisher) {
    let mut config = crate::sync::hosted_fake::smoke::test_config();
    config.blob_threshold = 1024 * 1024;
    rig.engine = Engine::new(
        SyncState::parse(&rig.saved).unwrap(),
        0,
        Publisher::keys(fx),
        Binding {
            remote_project_id: None,
            first_sync: false,
        },
        rig.remote.caps(),
        config,
    )
    .unwrap();
    rig.engine.set_history_interval(Some(1));
}

fn live_epoch(rig: &Publisher) -> String {
    serde_json::from_slice::<serde_json::Value>(&rig.saved).unwrap()["historyRead"]["liveEpoch"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn l5_revalidation_counts_304s_full_gets_and_bytes() {
    let Some(fake) = Fake::up_with_script(T0, &json!({}), Some(LEASE_FAKE)) else {
        return;
    };
    let fx = Fx::with_fake(fake);
    let mut a = writer(&fx);
    a.settle();
    let mut pair = Pair {
        novels: vec![Novel::new(), Novel::new()],
        previous: vec![None, None],
    };
    for scene in 0..SCENES {
        let draft = pair.novels[0].draft(1667, 19 + scene as u64 * 9173);
        pair.write(&mut a, 0, scene, &draft);
    }
    let first = checkpoint(&fx, &mut a, &mut pair, 0, "first-full");
    assert_eq!(first.full[BLOB], 0);
    let revise = |pair: &mut Pair, rig: &mut Publisher, author: usize, seed: usize| {
        let scene = (seed * 13) % SCENES;
        let draft = pair.novels[author].draft(140, (seed * 2227) as u64);
        pair.write(rig, author, scene, &draft);
    };

    revise(&mut pair, &mut a, 0, 1);
    let steady = checkpoint(&fx, &mut a, &mut pair, 0, "steady-delta");
    assert_eq!(steady.full[BLOB], 0);

    let old = live_epoch(&a);
    fx.fake.control_204(
        "/test/epoch",
        &json!({"account": fx.account_id(), "vault": fx.vault}).to_string(),
    );
    revise(&mut pair, &mut a, 0, 2);
    let epoch = checkpoint(&fx, &mut a, &mut pair, 0, "after-epoch-change");
    assert_ne!(live_epoch(&a), old, "the device must adopt the new epoch");

    revise(&mut pair, &mut a, 0, 3);
    let settled = checkpoint(&fx, &mut a, &mut pair, 0, "delta-after-epoch");

    restart(&fx, &mut a);
    a.settle();
    revise(&mut pair, &mut a, 0, 4);
    let restarted = checkpoint(&fx, &mut a, &mut pair, 0, "after-restart");

    let mut b = signed_in(&fx, "dccccccc");
    let download = receive(&mut b, &pair.paths());
    println!("L5 revalidation second-device-join: {}", download.line());
    revise(&mut pair, &mut b, 1, 5);
    let unseen = checkpoint(&fx, &mut b, &mut pair, 1, "second-device-first-full");

    fx.fake.control_204(
        "/test/epoch",
        &json!({"account": fx.account_id(), "vault": fx.vault}).to_string(),
    );
    revise(&mut pair, &mut b, 1, 6);
    let second_epoch = checkpoint(
        &fx,
        &mut b,
        &mut pair,
        1,
        "second-device-after-epoch-change",
    );
    for reads in [epoch, settled, restarted, unseen] {
        assert_eq!(reads.full[BLOB], 0);
    }
    assert_eq!(
        restarted.listings, 2,
        "restart anchors its saved head marker with one complete listing (2 pages)"
    );
    assert_eq!(second_epoch.full[BLOB], (SCENES - 1) as u64);
    for (label, reads) in [
        ("after-epoch-change", epoch),
        ("delta-after-epoch", settled),
        ("after-restart", restarted),
        ("second-device-first-full", unseen),
        ("second-device-after-epoch-change", second_epoch),
    ] {
        println!(
            "L5 revalidation summary {label}: blob_full_gets={} blob_bytes={} manifest_full_gets={} manifest_bytes={} listings={}",
            reads.full[BLOB],
            reads.full_bytes[BLOB],
            reads.full[super::growth::MANIFEST],
            reads.full_bytes[super::growth::MANIFEST],
            reads.listings,
        );
    }
}
