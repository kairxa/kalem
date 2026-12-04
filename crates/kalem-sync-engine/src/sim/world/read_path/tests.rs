use super::*;

#[test]
fn f1_fires_for_an_unreceived_live_version_with_no_lie() {
    let mut world = World::new(4, true);
    world.enable_read_path_checks();
    world.run(&[Op::Create { dev: 0, file: 0 }, Op::Tick { ms: 7 }]);
    assert!(world.quiesce());
    let key = world.key_for(0).expect("stored file key");
    let id = decode_id(key.id()).unwrap();
    let dev = 1;
    let mut image = world.devices[dev].engine.state().clone();
    assert!(image.history.accepted_cursor.is_some());
    assert!(image.history.floors.remove(&id).is_some());

    let check = |world: &mut World, expected| {
        world.read_path.as_mut().unwrap().findings.clear();
        let saved = std::mem::take(&mut world.devices[dev].saved.0);
        world.observe_read_path_persist(dev, image.to_json().as_bytes());
        world.devices[dev].saved.0 = saved;
        let checks: Vec<_> = world
            .read_path_findings()
            .iter()
            .map(|finding| finding.check)
            .collect();
        assert_eq!(checks, [expected]);
    };
    check(&mut world, "F1");
    world.apply(Op::Gone { file: 0 });
    let list = RemoteOp::List {
        prefix: crate::remote::Prefix::F,
        after: None,
    };
    let reply = world.exec_read_path(dev, &list);
    assert!(
        matches!(&reply.result, Ok(Reply::Listed { items, next: None, .. }) if items.iter().all(|row| row.key != key))
    );
    let evidence = world.read_path_reply(dev, &list, &reply.result);
    world.observe_read_path_reply(dev, true, evidence);
    check(&mut world, "F1-injected");
    world.remote.set_gone(&key, false);
    let get = RemoteOp::Get { key: key.clone() };
    let reply = world.exec_read_path(dev, &get);
    assert!(matches!(&reply.result, Ok(Reply::Object { .. })));
    let evidence = world.read_path_reply(dev, &get, &reply.result);
    world.observe_read_path_reply(dev, true, evidence);
    check(&mut world, "F1-injected");
    let reply = world.exec_read_path(dev, &list);
    assert!(
        matches!(&reply.result, Ok(Reply::Listed { items, next: None, .. }) if items.iter().any(|row| row.key == key))
    );
    let evidence = world.read_path_reply(dev, &list, &reply.result);
    world.observe_read_path_reply(dev, true, evidence);
    check(&mut world, "F1");
}

#[test]
fn page_ordinals_follow_continuations_and_keep_retries_on_the_same_page() {
    let mut fetch = FetchSeen::default();
    let after = Key::parse("f/aaaaaaaaaaaaaaaaaaaaaaaaaa").unwrap();
    let page_two = PageRequest::List(Some(after));
    assert_eq!(fetch.request(PageRequest::List(None)), 1);
    fetch.next = Some(page_two.clone());
    assert_eq!(fetch.request(page_two.clone()), 2);
    fetch.retrying_page = true;
    fetch.failed_pages.push(page_two.clone());
    assert_eq!(fetch.request(page_two), 2);
    let overlay = PageRequest::Changes(Some(Cursor::new("v1.0.2.0".to_owned())));
    assert_eq!(fetch.request(overlay), 1);
    assert!(
        !fetch.failed_pages.is_empty(),
        "the overlay belongs to the faulted List fetch"
    );
    assert_eq!(fetch.request(PageRequest::List(None)), 1);
    assert!(
        fetch.failed_pages.is_empty(),
        "a 410 relist starts a fresh fetch"
    );
}

#[test]
fn list_page_fault_is_bound_to_one_device_and_skips_page_one() {
    let mut world = World::new(4, false);
    world.run(&[
        Op::Create { dev: 0, file: 0 },
        Op::Create { dev: 0, file: 1 },
        Op::Tick { ms: 7 },
        Op::ShortPages { len: 1 },
        Op::PageFault {
            list: true,
            page: 2,
            kind: PageFaultKind::NotFound,
            n: 2,
        },
        Op::Retry { dev: 0 },
        Op::Retry { dev: 1 },
        Op::Tick { ms: 7 },
        Op::Tick { ms: 7 },
    ]);
    let injected: Vec<_> = world
        .trace
        .iter()
        .filter(|line| line.contains("list=true NotFound"))
        .map(|line| line.split_whitespace().skip(1).collect::<Vec<_>>())
        .collect();
    assert_eq!(injected.len(), 2);
    assert_eq!(injected[0], injected[1]);
    assert_eq!(injected[0][1..3], ["page", "2"]);
}

#[test]
fn readpath_a_hot_key_cannot_exhaust_the_drive_bound() {
    use crate::sim::{Mix, World, gen_ops_mix};

    let seed = 4;
    let mut world = World::new(seed, true);
    world.enable_read_path_checks();
    world.run(&gen_ops_mix(seed, 80, Mix::Faults));
    assert!(world.quiesce());
    assert!(
        !world.read_path_findings().iter().any(|f| f.check == "F4"),
        "a hot key ran until the drive bound"
    );
}

#[test]
fn readpath_retried_page_can_certify_a_cut() {
    let mut world = World::new(4, true);
    let later = Op::Tick { ms: 7 };
    world.run(&[
        Op::Create { dev: 0, file: 0 },
        later,
        Op::ShortPages { len: 1 },
        Op::PageFault {
            list: false,
            page: 2,
            kind: PageFaultKind::Lost,
            n: 1,
        },
        Op::Create { dev: 0, file: 1 },
        Op::Create { dev: 0, file: 2 },
        Op::Retry { dev: 1 },
        later,
        later,
    ]);
    assert!(world.quiesce());
    assert!(
        world
            .trace
            .iter()
            .any(|line| line.contains("d1 page 2 list=false Lost"))
    );
    assert!(
        world.devices[1]
            .engine
            .state()
            .history
            .accepted_cursor
            .is_some(),
        "the retried fetch certified a cut"
    );
    assert!(
        !world
            .read_path_findings()
            .iter()
            .any(|f| { f.check == "F1" && f.detail.contains("with a faulted page") }),
        "a successful retry clears the fault on that page"
    );
}

#[test]
fn readpath_a_faulted_page_still_cannot_certify_a_cut() {
    let mut world = World::new(4, true);
    world.enable_read_path_checks();
    world.run(&[Op::Create { dev: 0, file: 0 }, Op::Tick { ms: 7 }]);
    assert!(world.quiesce());
    let dev = 1;
    let cursor = world.devices[dev]
        .engine
        .state()
        .history
        .accepted_cursor
        .clone()
        .unwrap();
    let page = RemoteOp::List {
        prefix: crate::remote::Prefix::All,
        after: None,
    };
    world.observe_read_path_send(dev, &page);
    world.read_path.as_mut().unwrap().devices[dev]
        .fetch
        .request(PageRequest::List(None));
    let mut evidence = world
        .read_path_reply(dev, &page, &Err(Fault::NotFound))
        .unwrap();
    evidence.prior_cut = None;
    world.observe_read_path_reply(dev, true, Some(evidence));
    let image = world.devices[dev].saved.0.clone();
    world.devices[dev].saved.0.clear();
    world.observe_read_path_persist(dev, &image);
    assert!(
        world.read_path.as_ref().unwrap().devices[dev]
            .faulted_cut
            .as_ref()
            == Some(&cursor)
    );
    assert!(
        world
            .read_path_findings()
            .iter()
            .any(|f| { f.check == "F1" && f.detail.contains("with a faulted page") })
    );
}
