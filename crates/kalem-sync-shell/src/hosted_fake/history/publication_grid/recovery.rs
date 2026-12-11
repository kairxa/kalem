use super::*;
use kalem_sync_engine::hist::Manifest;

mod competing;
mod damage;
mod epoch;

#[derive(Clone, Copy, Debug)]
enum ReplyRace {
    LostBeforeWrite,
    LostSuccess,
    ExactCurrent,
    StaleParent,
    SameBindingResume,
    RestartAfterLostSuccess,
}

struct World<'a> {
    fx: &'a Fx,
    authored: Authored,
    rig: Publisher,
    live: LivePointer,
    reader: CaptureReader,
    oid: String,
    prior: Checkpoint,
    tip: HistoryRef,
}

impl<'a> World<'a> {
    fn second(fx: &'a Fx) -> Self {
        let authored = Authored::new();
        let queue = authored.discover();
        let reader = authored.reader();
        let mut rig = Publisher::new(fx);
        let live = LivePointer::plant(fx, &mut rig);
        rig.settle();
        stage(&reader, &mut rig, queue[0]);
        let accepted = send(fx, &mut rig, &reader, queue[0], None, Mutation::Clean).unwrap();
        let tip = (accepted.key.clone(), accepted.version.clone());
        let prior = accepted
            .inspect(fx, &mut rig, true, VERSIONS[0], None, &live)
            .unwrap();
        let front = queue[1];
        let oid = front.oid.0.to_string();
        stage(&reader, &mut rig, front);
        persist_intent(&mut rig, &oid);
        Self {
            fx,
            authored,
            rig,
            live,
            reader,
            oid,
            prior,
            tip,
        }
    }

    fn step(&mut self, exec: impl FnOnce(&mut HostedRemote, RemoteOp) -> RemoteResult) {
        supply_history_blob(&self.reader, self.rig.now, &mut self.rig.engine);
        let wait = self.rig.step_with(exec);
        if self.confirmed() {
            return;
        }
        match wait {
            Some(Some(at)) => self.rig.now = self.rig.now.max(at),
            other => continue_publication(&mut self.rig, other),
        }
    }

    fn confirmed(&self) -> bool {
        self.rig.engine.history_confirmed_oid(1) == Some(self.oid.as_str())
    }

    fn pending(&self) {
        assert!(
            self.rig.engine.history_pending_oid() == Some(self.oid.as_str()),
            "the staged OID remains pending"
        );
        assert!(!self.confirmed());
        assert!(saved_outbox(&self.rig)["oid"] == self.oid);
    }

    fn finish(self, accepted: Accepted, full: bool) {
        self.finish_with_parent(accepted, full, true);
    }

    fn finish_with_parent(mut self, accepted: Accepted, full: bool, has_parent: bool) {
        assert!(self.confirmed());
        assert!(saved_outbox(&self.rig).is_null());
        let tip = (accepted.key.clone(), accepted.version.clone());
        accepted
            .inspect(
                self.fx,
                &mut self.rig,
                full,
                VERSIONS[1],
                has_parent.then_some(&self.prior),
                &self.live,
            )
            .unwrap();
        self.live.check(self.fx, &mut self.rig);
        let mut fresh = Publisher::for_device(self.fx, "dccccccc");
        fresh.settle();
        self.live.check(self.fx, &mut fresh);
        let state = kalem_sync_engine::state::SyncState::parse(&fresh.saved).unwrap();
        let head = &state.history.heads[tip.0.device()];
        assert!(head.evidence.key == tip.0 && head.version == tip.1 && head.archive_complete);
    }
}

fn accepted(op: &RemoteOp, response: &RemoteResult) -> Accepted {
    let RemoteOp::HistoryAppend { key, body, .. } = op else {
        unreachable!()
    };
    let Ok(Reply::Stored {
        version: Some(version),
        ..
    }) = &response.result
    else {
        panic!("the exact append did not land");
    };
    Accepted {
        key: key.clone(),
        version: version.clone(),
        wire: body.bytes().to_vec(),
    }
}

fn drive_reply_race(world: &mut World<'_>, race: ReplyRace) -> Accepted {
    let staged = saved_outbox(&world.rig);
    let ref_tip = world.tip.clone();
    let mut first = false;
    let world_fx = world.fx;
    let mut landed = None;
    let mut exact_reads = 0;
    let mut reopened = false;
    for _ in 0..128 {
        world.step(|remote, mut op| {
            let RemoteOp::HistoryAppend {
                key, parent, tip, ..
            } = &op
            else {
                if let RemoteOp::Get { key } = &op
                    && key.as_str() == staged["key"].as_str().unwrap()
                    && first
                {
                    exact_reads += 1;
                }
                return remote.exec_proven(&op);
            };
            assert!(tip.as_ref() == Some(&ref_tip) && parent.as_ref() == Some(&ref_tip));
            if first {
                assert!(
                    landed.is_none() && exact_reads > 0,
                    "retry requires an exact-key read"
                );
                assert_eq!(staged["key"], key.wire_key());
                let RemoteOp::HistoryAppend { body, .. } = &op else {
                    unreachable!()
                };
                let keys = Publisher::keys(world_fx);
                let manifest = Manifest::open(&keys, key, body.bytes()).unwrap();
                let meta: serde_json::Value =
                    serde_json::from_slice(&manifest.meta().canonical_json()).unwrap();
                assert_eq!(meta, staged["meta"]);
                let reply = remote.exec_proven(&op);
                landed = Some(accepted(&op, &reply));
                return reply;
            }
            assert_eq!(key.wire_key(), staged["key"].as_str().unwrap());
            first = true;
            match race {
                ReplyRace::LostBeforeWrite | ReplyRace::SameBindingResume => RemoteResult {
                    account_stamp: None,
                    charged: 0,
                    epoch: op.write_epoch().cloned(),
                    result: Err(Fault::Lost),
                    budget_key: None,
                },
                ReplyRace::LostSuccess
                | ReplyRace::RestartAfterLostSuccess
                | ReplyRace::ExactCurrent => {
                    let mut reply = remote.exec_proven(&op);
                    landed = Some(accepted(&op, &reply));
                    if !matches!(race, ReplyRace::ExactCurrent) {
                        reply.result = Err(Fault::Lost);
                        return reply;
                    }
                    let reply = remote.exec_proven(&op);
                    assert!(matches!(&reply.result,
                        Ok(Reply::Precondition { current: Current::Known(Some(row)) })
                            if row.key.as_str() == key.wire_key()
                                && Some(&row.version) == landed.as_ref().map(|row| &row.version)));
                    reply
                }
                ReplyRace::StaleParent => {
                    let RemoteOp::HistoryAppend { ref mut parent, .. } = op else {
                        unreachable!()
                    };
                    parent.as_mut().unwrap().1 = Version::new("superseded-parent".into());
                    let reply = remote.exec_proven(&op);
                    assert_eq!(reply.result.as_ref().err(), Some(&Fault::StaleParent));
                    reply
                }
            }
        });
        if world.confirmed() {
            assert!(
                exact_reads > 0,
                "confirmation requires authentic exact-key evidence"
            );
            return landed.unwrap();
        }
        if first && exact_reads == 0 {
            world.pending();
            if matches!(
                race,
                ReplyRace::SameBindingResume | ReplyRace::RestartAfterLostSuccess
            ) && !reopened
            {
                reopened = true;
                world.rig.engine.set_history_interval(None);
                assert!(world.rig.engine.history_pending_oid().is_none());
                assert_eq!(saved_outbox(&world.rig), staged);
                world.rig.reopen(world.fx);
                world.pending();
            }
        }
    }
    panic!(
        "{race:?} did not settle with the exact OID, attempted={first}, landed={}, exact reads={exact_reads}",
        landed.is_some()
    )
}

#[test]
fn authored_publication_grid_recovers_exact_replies_and_same_binding_resume() {
    for race in [
        ReplyRace::LostBeforeWrite,
        ReplyRace::LostSuccess,
        ReplyRace::ExactCurrent,
        ReplyRace::StaleParent,
        ReplyRace::SameBindingResume,
        ReplyRace::RestartAfterLostSuccess,
    ] {
        let Some(fx) = Fx::setup(serde_json::json!({})) else {
            return;
        };
        measure(&fx, race, || {
            let mut world = World::second(&fx);
            let accepted = drive_reply_race(&mut world, race);
            world.finish(accepted, false);
        });
    }
}

#[test]
fn authored_publication_grid_keeps_pending_work_in_the_binding_that_owns_it() {
    let Some(old) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let Some(new) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let mut source = World::second(&old);
    let retained = saved_outbox(&source.rig);
    let mut new_writer = Publisher::new(&new);
    new_writer.settle();
    let live = LivePointer::plant(&new, &mut new_writer);
    new_writer.refresh();
    let front = source.authored.discover()[0];
    source.rig.engine.set_history_interval(None);

    measure(&old, "retired binding pending", || {
        let before = source.rig.history_appends;
        source.rig.settle();
        assert_eq!(source.rig.history_appends, before);
        assert!(saved_outbox(&source.rig)["oid"] == source.oid);
        source.live.check(&old, &mut source.rig);
    });
    measure(&new, "fresh binding publication", || {
        assert!(saved_outbox(&new_writer).is_null());
        stage(&source.reader, &mut new_writer, front);
        let accepted = send(
            &new,
            &mut new_writer,
            &source.reader,
            front,
            None,
            Mutation::Clean,
        )
        .unwrap();
        assert_eq!(accepted.key.counter(), 1);
        let tip = (accepted.key.clone(), accepted.version.clone());
        accepted
            .inspect(&new, &mut new_writer, true, VERSIONS[0], None, &live)
            .unwrap();
        let mut fresh = Publisher::for_device(&new, "dccccccc");
        fresh.settle();
        live.check(&new, &mut fresh);
        let state = kalem_sync_engine::state::SyncState::parse(&fresh.saved).unwrap();
        let head = &state.history.heads[tip.0.device()];
        assert!(head.evidence.key == tip.0 && head.version == tip.1 && head.archive_complete);
    });
    assert!(saved_outbox(&source.rig) == retained);
    source.rig.reopen(&old);
    measure(&old, "explicit same-binding resume", || {
        source.pending();
        let accepted = drive_reply_race(&mut source, ReplyRace::LostBeforeWrite);
        source.finish(accepted, false);
    });
}
