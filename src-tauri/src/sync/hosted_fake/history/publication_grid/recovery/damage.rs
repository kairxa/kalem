use kalem_sync_engine::engine::{HistoryWait, history_write::HistoryPublishHold};
use kalem_sync_engine::remote::{Body, Change, Listed};

use super::*;

#[derive(Clone, Copy, Debug)]
enum Case {
    H2Contradiction,
    H4LandedDeltaOverDamage,
    H6RewrittenTip,
    H8MissingOwnTip,
}

struct EditedTip {
    key: Key,
    replacement: Option<Listed>,
    corrupt: Body,
}

impl EditedTip {
    fn new(world: &World<'_>, case: Case) -> Self {
        let key = Key::parse_remote(&world.tip.0.wire_key()).unwrap();
        let bytes = b"unreadable History manifest".to_vec();
        let replacement = (!matches!(case, Case::H8MissingOwnTip)).then(|| Listed {
            key: key.clone(),
            version: Version::new("rewritten-tip".into()),
            size: bytes.len() as u64,
            hash: Some(part_hash(&bytes)),
            parts: 1,
        });
        Self {
            key,
            replacement,
            corrupt: Body::inline(bytes),
        }
    }

    fn overlay(&self, op: &RemoteOp, mut reply: RemoteResult) -> RemoteResult {
        match &mut reply.result {
            Ok(Reply::Listed { items, .. }) => {
                if let Ok(index) = items.binary_search_by(|row| row.key.cmp(&self.key)) {
                    if let Some(row) = &self.replacement {
                        items[index] = row.clone();
                    } else {
                        items.remove(index);
                    }
                }
            }
            Ok(Reply::Changes { items, .. }) => {
                items.retain(|item| match item {
                    Change::Now(row) => row.key != self.key,
                    Change::Gone(key) => *key != self.key,
                });
                items.push(
                    self.replacement
                        .clone()
                        .map_or_else(|| Change::Gone(self.key.clone()), Change::Now),
                );
            }
            _ if matches!(op, RemoteOp::Get { key } if *key == self.key) => {
                reply.result = self
                    .replacement
                    .as_ref()
                    .map_or(Err(Fault::NotFound), |row| {
                        Ok(Reply::Object {
                            version: row.version.clone(),
                            parts: 1,
                            body: self.corrupt.clone(),
                        })
                    });
            }
            _ => {}
        }
        reply
    }
}

fn contradict(fx: &Fx, op: &RemoteOp) {
    let RemoteOp::HistoryAppend {
        key,
        tip: Some((tip, version)),
        body,
        ..
    } = op
    else {
        unreachable!()
    };
    let keys = Publisher::keys(fx);
    let wire = key.wire_key();
    let context = Context::new("hist", &fx.vault, &wire);
    let opened = envelope::open(body.bytes(), keys.content.expose(), &context).unwrap();
    let mut meta: serde_json::Value = serde_json::from_slice(&opened.meta).unwrap();
    meta["time"] = serde_json::json!(meta["time"].as_u64().unwrap() + 1);
    let contradictory = envelope::seal(
        keys.content.expose(),
        &context,
        &serde_json::to_vec(&meta).unwrap(),
        &opened.payload,
    )
    .unwrap();
    let reference = format!("{} {}", tip.wire_key(), version.as_str());
    let reply = put_history(
        fx,
        &fx.vault,
        &fx.epoch,
        &wire,
        &contradictory,
        &reference,
        Some(&reference),
    );
    assert_eq!(
        reply.status(),
        201,
        "the fake accepted the contradictory exact key"
    );
}

fn finish_case(mut world: World<'_>, case: Case) {
    let staged = saved_outbox(&world.rig);
    let edited = EditedTip::new(&world, case);
    let original = world.tip.clone();
    let fx = world.fx;
    let mut attempted = false;
    let mut publication = None;
    let mut landed_delta = None;
    let mut after_201 = false;
    for _ in 0..128 {
        let had_201 = after_201;
        let disk = saved_outbox(&world.rig);
        let wait = drive_case(
            &mut world,
            case,
            &edited,
            &mut attempted,
            |remote, mut op| {
                let RemoteOp::HistoryAppend {
                    tip, parent, key, ..
                } = &mut op
                else {
                    unreachable!()
                };
                assert!(
                    tip.as_ref() == Some(&original)
                        || matches!(case, Case::H6RewrittenTip | Case::H8MissingOwnTip)
                );
                assert_eq!(key.wire_key(), staged["key"].as_str().unwrap());
                if after_201 {
                    panic!("a repair 201 cannot cause a second append");
                }
                match case {
                    Case::H2Contradiction => {
                        contradict(fx, &op);
                        let reply = remote.exec_proven(&op);
                        assert!(matches!(
                            reply.result,
                            Ok(Reply::Precondition {
                                current: Current::Known(Some(_))
                            })
                        ));
                        reply
                    }
                    Case::H4LandedDeltaOverDamage => {
                        let mut reply = remote.exec_proven(&op);
                        assert!(landed_delta.replace(accepted(&op, &reply)).is_none());
                        reply.result = Err(Fault::Lost);
                        reply
                    }
                    Case::H6RewrittenTip | Case::H8MissingOwnTip if parent.is_none() => {
                        assert!(disk["key"] == staged["key"]);
                        assert!(disk["meta"]["tx_id"] == staged["meta"]["tx_id"]);
                        assert_eq!(disk["meta"]["full"], true);
                        assert!(disk["parent"].is_null());
                        if matches!(case, Case::H6RewrittenTip) {
                            assert!(tip.as_ref().is_some_and(|(key, version)| {
                                *key == original.0
                                    && *version == edited.replacement.as_ref().unwrap().version
                            }));
                        } else {
                            assert!(
                                tip.is_none(),
                                "missing own tip repairs with Kalem-History-Tip: *"
                            );
                        }
                        *tip = Some(original.clone());
                        let reply = remote.exec_proven(&op);
                        assert!(publication.replace(accepted(&op, &reply)).is_none());
                        after_201 = true;
                        reply
                    }
                    Case::H6RewrittenTip | Case::H8MissingOwnTip => RemoteResult {
                        account_stamp: None,
                        charged: 0,
                        epoch: Some(fx.epoch.clone()),
                        result: Err(Fault::StaleTip),
                        budget_key: None,
                    },
                }
            },
        );
        if world.confirmed() {
            assert!(matches!(case, Case::H6RewrittenTip | Case::H8MissingOwnTip));
            world.finish_with_parent(
                publication.unwrap(),
                true,
                matches!(case, Case::H6RewrittenTip),
            );
            return;
        }
        if after_201 && !had_201 {
            world.pending();
            assert_eq!(
                world.rig.engine.status(&world.rig.gov).history_wait,
                Some(HistoryWait::Damaged)
            );
        }
        if attempted
            && wait.is_some_and(|at| at.is_none_or(|at| at > world.rig.now))
            && world
                .rig
                .engine
                .history_blob_needed(world.rig.now)
                .is_none()
        {
            break;
        }
        if let Some(Some(at)) = wait {
            world.rig.now = world.rig.now.max(at);
        }
    }
    assert!(attempted && !matches!(case, Case::H6RewrittenTip | Case::H8MissingOwnTip));
    world.pending();
    assert_eq!(saved_outbox(&world.rig), staged);
    let state = world.rig.engine.status(&world.rig.gov);
    assert!(!state.history_repair);
    if matches!(case, Case::H2Contradiction) {
        assert_eq!(
            world.rig.engine.history_publish_hold(world.rig.now),
            Some(HistoryPublishHold::Conflict)
        );
    } else {
        assert_eq!(state.history_wait, Some(HistoryWait::Damaged));
    }
    if let Some(delta) = landed_delta {
        delta
            .inspect(
                fx,
                &mut world.rig,
                false,
                VERSIONS[1],
                Some(&world.prior),
                &world.live,
            )
            .unwrap();
    }
    world.live.check(fx, &mut world.rig);
    let mut fresh = Publisher::for_device(fx, "dccccccc");
    fresh.settle();
    world.live.check(fx, &mut fresh);
}

fn drive_case(
    world: &mut World<'_>,
    case: Case,
    edited: &EditedTip,
    attempted: &mut bool,
    append: impl FnOnce(&mut HostedRemote, RemoteOp) -> RemoteResult,
) -> Option<Option<Millis>> {
    supply_history_blob(&world.reader, world.rig.now, &mut world.rig.engine);
    world.rig.step_with(|remote, op| {
        if matches!(op, RemoteOp::HistoryAppend { .. }) {
            assert!(
                !*attempted || matches!(case, Case::H6RewrittenTip | Case::H8MissingOwnTip),
                "pending case issued a second append"
            );
            *attempted = true;
            return append(remote, op);
        }
        let reply = remote.exec_proven(&op);
        if *attempted && !matches!(case, Case::H2Contradiction) {
            edited.overlay(&op, reply)
        } else {
            reply
        }
    })
}

#[test]
fn authored_publication_grid_holds_or_repairs_damaged_own_heads() {
    for case in [
        Case::H2Contradiction,
        Case::H4LandedDeltaOverDamage,
        Case::H6RewrittenTip,
        Case::H8MissingOwnTip,
    ] {
        let Some(fx) = Fx::setup(serde_json::json!({})) else {
            return;
        };
        measure(&fx, case, || finish_case(World::second(&fx), case));
    }
}
