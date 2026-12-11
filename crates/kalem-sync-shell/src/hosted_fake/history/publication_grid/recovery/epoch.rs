use kalem_sync_engine::remote::{Change, Current};

use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Proof {
    MatchingRow,
    RefusedCreate,
}

fn next_epoch(epoch: &ProofEpoch) -> ProofEpoch {
    let (incarnation, generation) = epoch.as_str().rsplit_once('_').unwrap();
    let generation = generation.parse::<u64>().unwrap() + 1;
    ProofEpoch::parse(&format!("{incarnation}_{generation}")).unwrap()
}

#[test]
fn authored_publication_grid_reproves_old_dependency_at_the_new_epoch() {
    for proof in [Proof::MatchingRow, Proof::RefusedCreate] {
        let Some(fx) = Fx::setup(serde_json::json!({})) else {
            return;
        };
        measure(&fx, proof, || run(World::second(&fx), proof));
    }
}

fn run(mut world: World<'_>, proof: Proof) {
    let old = world.fx.epoch.clone();
    let new = next_epoch(&old);
    let expected_blob = bid(&Publisher::keys(world.fx).blob, VERSIONS[1]);
    let mut stored_version = None;
    let mut switched = false;
    let mut matching_row = false;
    let mut refused = false;
    let mut recorded = None;
    for _ in 0..128 {
        let was_switched = switched;
        let disk = serde_json::from_slice::<serde_json::Value>(&world.rig.saved).unwrap();
        world.step(|remote, mut op| {
            if switched && op.is_fenced_write() {
                assert!(op.write_epoch() == Some(&new), "write used the old epoch");
            }
            match &mut op {
                RemoteOp::HistoryBlobCreate { key, epoch, .. }
                    if switched && key.id() == expected_blob =>
                {
                    assert!(
                        proof == Proof::RefusedCreate,
                        "a restated row needs no create"
                    );
                    assert!(!refused, "one refused create proves the blob");
                    *epoch = Some(old.clone());
                    let mut reply = remote.exec_proven(&op);
                    assert!(matches!(&reply.result,
                        Ok(Reply::Precondition { current: Current::Known(Some(row)) })
                            if Some(&row.version) == stored_version.as_ref()
                    ));
                    refused = true;
                    reply.epoch = Some(new.clone());
                    reply
                }
                RemoteOp::HistoryBlobCreate { key, .. } if key.id() == expected_blob => {
                    let reply = remote.exec_proven(&op);
                    let Ok(Reply::Stored {
                        version: Some(version),
                        ..
                    }) = &reply.result
                    else {
                        panic!("the History dependency must land before changing epochs");
                    };
                    stored_version = Some(version.clone());
                    reply
                }
                RemoteOp::HistoryAppend { epoch, .. } if !switched => {
                    assert!(*epoch == Some(old.clone()));
                    assert!(stored_version.is_some());
                    switched = true;
                    RemoteResult {
                        account_stamp: None,
                        charged: 0,
                        epoch: Some(new.clone()),
                        result: Err(Fault::StaleEpoch),
                        budget_key: None,
                    }
                }
                RemoteOp::HistoryAppend { epoch, .. } => {
                    let reproved = match proof {
                        Proof::MatchingRow => matching_row && !refused,
                        Proof::RefusedCreate => refused && !matching_row,
                    };
                    assert!(
                        reproved,
                        "append must follow current-epoch exact-key reproof"
                    );
                    assert!(disk["historyRead"]["liveEpoch"] == new.as_str());
                    *epoch = Some(old.clone());
                    let mut reply = remote.exec_proven(&op);
                    assert!(recorded.replace(accepted(&op, &reply)).is_none());
                    reply.epoch = Some(new.clone());
                    reply
                }
                RemoteOp::Get { key } if switched && key.id() == expected_blob => {
                    panic!("the new epoch read the blob: own bytes need no read (B3)");
                }
                _ => {
                    let mut reply = remote.exec_proven(&op);
                    if switched && reply.epoch.as_ref() == Some(&old) {
                        reply.epoch = Some(new.clone());
                        matching_row |= observe_row(
                            &mut reply.result,
                            &expected_blob,
                            stored_version.as_ref(),
                            proof,
                        );
                    }
                    reply
                }
            }
        });
        if world.confirmed() {
            world.finish(recorded.unwrap(), false);
            return;
        }
        if switched && !was_switched {
            world.pending();
            world.rig.engine.apply_retry();
        }
    }
    panic!("the new epoch did not confirm the owed publication");
}

fn observe_row(
    result: &mut Result<Reply, Fault>,
    bid: &str,
    version: Option<&Version>,
    proof: Proof,
) -> bool {
    let mut matched = false;
    let mut keep = |row: &kalem_sync_engine::remote::Listed| {
        if !row.key.is_blob() || row.key.id() != bid {
            return true;
        }
        if proof == Proof::RefusedCreate {
            return false;
        }
        matched |= Some(&row.version) == version;
        true
    };
    match result {
        Ok(Reply::Listed { items, .. }) => items.retain(&mut keep),
        Ok(Reply::Changes { items, .. }) => items.retain(|item| match item {
            Change::Now(row) => keep(row),
            Change::Gone(_) => true,
        }),
        _ => {}
    }
    matched
}
