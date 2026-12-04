use super::*;

#[derive(Clone, Copy, Debug)]
enum Race {
    H3CompetingTransaction,
    H7HigherTip,
}

fn clone_append(world: &mut World<'_>, race: Race) -> RemoteOp {
    let keys = Publisher::keys(world.fx);
    let (base, version) = &world.tip;
    let body = world.rig.read(Key::parse_remote(&base.wire_key()).unwrap());
    let base_cut = Manifest::open(&keys, base, body.bytes())
        .unwrap()
        .materialize(None)
        .unwrap();
    let offset = match race {
        Race::H3CompetingTransaction => 1,
        Race::H7HigherTip => 2,
    };
    let key = HistoryKey::new(base.device().clone(), base.counter() + offset).unwrap();
    let prior = base_cut.meta();
    let prepared = prepare_history(
        &keys,
        &HistoryWrite {
            key: key.clone(),
            time: prior.time,
            reason: &prior.reason,
            title: prior.title.as_deref(),
            parent: Some(base),
            previous: None,
            confirmed: 1,
            publication: HistoryPublication::AfterGap,
            floors: base_cut.witnesses(),
            history_only_blob_sizes: &[],
            pub_id: None,
        },
        &HistoryCut {
            archive: base_cut.archive().clone(),
            witnesses: base_cut.witnesses().clone(),
            coverage: base_cut.coverage().clone(),
        },
        &HistoryServiceLimits {
            trial: true,
            single_put_max: SINGLE_PUT_MAX,
        },
    )
    .unwrap();
    RemoteOp::HistoryAppend {
        epoch: Some(world.fx.epoch.clone()),
        key,
        tip: Some((base.clone(), version.clone())),
        parent: None,
        body: prepared.candidate().seal(&keys).unwrap(),
    }
}

fn finish_race(mut world: World<'_>, race: Race) {
    let op = clone_append(&mut world, race);
    let response = world.rig.remote.exec_proven(&op);
    let clone = accepted(&op, &response);
    let clone_tip = (clone.key.clone(), clone.version.clone());
    world.prior = clone
        .inspect(
            world.fx,
            &mut world.rig,
            true,
            VERSIONS[0],
            Some(&world.prior),
            &world.live,
        )
        .unwrap();
    let staged = saved_outbox(&world.rig);
    let mut refused = false;
    let mut landed = None;
    let keys = Publisher::keys(world.fx);
    for _ in 0..128 {
        world.step(|remote, op| {
            let reply = remote.exec_proven(&op);
            let RemoteOp::HistoryAppend {
                key,
                tip,
                parent,
                body,
                ..
            } = &op
            else {
                return reply;
            };
            if !refused {
                assert_eq!(staged["key"], key.wire_key());
                assert!(parent.is_some());
                match race {
                    Race::H3CompetingTransaction => assert!(matches!(&reply.result,
                        Ok(Reply::Precondition { current: Current::Known(Some(row)) })
                            if row.version == clone_tip.1)),
                    Race::H7HigherTip => {
                        assert_eq!(reply.result.as_ref().err(), Some(&Fault::StaleTip))
                    }
                }
                refused = true;
            } else {
                assert!(landed.is_none() && tip.as_ref() == Some(&clone_tip));
                assert!(key.counter() > clone_tip.0.counter() && parent.is_none());
                let manifest = Manifest::open(&keys, key, body.bytes()).unwrap();
                let meta: serde_json::Value =
                    serde_json::from_slice(&manifest.meta().canonical_json()).unwrap();
                assert_ne!(meta["tx_id"], staged["meta"]["tx_id"]);
                landed = Some(accepted(&op, &reply));
            }
            reply
        });
        if world.confirmed() {
            world.finish(landed.unwrap(), true);
            return;
        }
        if landed.is_none() {
            world.pending();
        }
    }
    panic!("the push did not recover above the competing tip");
}

#[test]
fn authored_publication_grid_recovers_competing_own_tips() {
    for race in [Race::H3CompetingTransaction, Race::H7HigherTip] {
        let Some(fx) = Fx::setup(serde_json::json!({})) else {
            return;
        };
        measure(&fx, race, || finish_race(World::second(&fx), race));
    }
}
