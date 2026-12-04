use super::*;

#[test]
fn a_merge_tomb_waits_while_the_losers_edited_file_stands() {
    let (mut h, loser, path) = a_sighted_folder_clash(true);
    let loser_id = if loser == 0 { "folda001" } else { "foldb001" };
    let loser_key = h.key_of(path, Some(loser_id));
    h.advance(61_000);
    h.ping(loser);
    h.advance(1_200);
    let batch = h.apply_prefix_without_finish(loser, 0);
    assert!(
        batch
            .ops
            .iter()
            .any(|op| matches!(op, ApplyOp::Write { path: at, .. } if at == path)),
        "the merge writes the winner over the loser"
    );
    let edited = format!("id: {loser_id}\nedited: yes\n").into_bytes();
    let at = h.at();
    h.devices[loser]
        .local
        .write(at, path, edited.clone(), Origin::Kalem);
    let reply = h.devices[loser]
        .local
        .exec(&crate::local::LocalOp::Apply(batch));
    h.devices[loser]
        .engine
        .finish(at, crate::engine::Done::Local(reply));
    let puts = h.put_keys[loser].len();
    h.drive(loser);
    let tombed = h.put_keys[loser][puts..]
        .iter()
        .zip(&h.put_bodies[loser][puts..])
        .any(|(key, body)| {
            *key == loser_key
                && matches!(
                    crate::vault::open(&h.keys, key, body),
                    Ok(crate::vault::Opened::Tomb(_))
                )
        });
    assert!(
        h.local_files(loser).get(path) == Some(&edited),
        "the loser's edited file stands"
    );
    assert!(!tombed, "no merge tomb while the loser's file stands");
    for _ in 0..3 {
        h.advance(61_000);
        h.ping_all();
        h.advance(1_200);
        h.settle();
    }
    assert!(
        h.conflict_copies(loser).contains(&edited),
        "the edit survives in a conflict copy"
    );
    let stored = h.remote.exec(&RemoteOp::Get {
        key: loser_key.clone(),
    });
    let Ok(crate::remote::Reply::Object { body, .. }) = stored else {
        panic!("the loser's key is stored");
    };
    assert!(
        matches!(
            crate::vault::open(&h.keys, &loser_key, body.bytes()),
            Ok(crate::vault::Opened::Tomb(_))
        ),
        "the loser's merge tomb lands after the redo"
    );
}

#[test]
fn a_list_only_cached_fallback_settles_no_grace() {
    let (mut h, loser, _) = a_sighted_folder_clash(false);
    h.advance(61_000);
    h.remote.busy_next(2, None);
    let puts = h.counts[loser].puts;
    for _ in 0..2 {
        h.drive(loser);
        h.advance(3_000);
    }
    assert_eq!(
        h.counts[loser].puts, puts,
        "no merge tomb on the cached view"
    );
    assert!(
        h.conflict_copies(loser).is_empty(),
        "no merge copy on the cached view"
    );
    h.advance(61_000);
    h.settle();
    assert!(
        !h.conflict_copies(loser).is_empty(),
        "the merge goes on a fresh listing"
    );
}

#[test]
fn a_hosted_cached_round_with_a_hint_pending_settles_no_grace() {
    let (mut h, loser, _) = a_sighted_folder_clash(true);
    h.advance(51_000);
    h.write(
        loser,
        "manuscript/c.md",
        scene("s3scene1", "c"),
        Origin::Kalem,
    );
    h.advance(9_500);
    h.ping(loser);
    h.advance(500);
    let (puts, lists) = (h.counts[loser].puts, h.counts[loser].lists);
    h.drive(loser);
    assert_eq!(h.counts[loser].lists, lists, "a cached push round");
    assert_eq!(h.counts[loser].puts, puts + 1, "only the scene pushes");
    assert!(
        h.conflict_copies(loser).is_empty(),
        "no merge while the hint waits"
    );
    h.advance(1_200);
    h.settle();
    assert!(
        !h.conflict_copies(loser).is_empty(),
        "the merge goes after the hint's fetch"
    );
}

#[test]
fn provisional_k6_refused_404_backs_off_writes() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body"),
        Origin::Kalem,
    );
    h.settle();
    h.remote.refuse_next(1, 404);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body plus"),
        Origin::Kalem,
    );
    h.advance(10_000);
    h.drive(a);
    assert_eq!(h.counts[a].puts, 2, "the refused push went out");
    assert!(!h.gov.admits(h.at(), Lane::Writes), "writes back off");
    assert!(h.gov.admits(h.at(), Lane::Reads), "reads still admit");
    h.drive(a);
    assert_eq!(h.counts[a].puts, 2, "no second PUT in the window");
    h.advance(10_000);
    h.settle();
    assert_eq!(h.counts[a].puts, 3, "the retry went out");
    assert_eq!(
        h.remote_files().get("manuscript/a.md").expect("the scene"),
        &scene("s1scene1", "body plus"),
        "the retry lands"
    );
}

#[test]
fn an_unparseable_file_without_an_id_syncs_opaque_at_no_entry() {
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    h.write(
        a,
        "research/raw.md",
        vec![0xff, 0xfe, 0xfd, b'\n'],
        Origin::Other,
    );
    h.advance(61_000);
    h.settle();
    h.advance(61_000);
    h.settle();
    assert!(
        h.remote_files().contains_key("research/raw.md"),
        "the opaque file lands"
    );
}

#[test]
fn a_failed_apply_parks_without_a_rescan() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    let b = h.add_device(true);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body"),
        Origin::Kalem,
    );
    h.settle();
    assert!(h.local_files(b).contains_key("manuscript/a.md"), "b synced");
    h.lock(a, "manuscript/a.md");
    h.write(
        b,
        "manuscript/a.md",
        scene("s1scene1", "body plus"),
        Origin::Kalem,
    );
    h.advance(10_000);
    h.drive(b);
    h.ping(a);
    h.advance(1_200);
    h.drive(a);
    let notices = h.devices[a].engine.status(&h.gov).notices;
    assert!(
        notices
            .iter()
            .any(|n| n.text == "a file is locked or can't be written; sync retries when it changes"),
        "the park is noticed: {notices:?}"
    );
    h.drive(a);
    let scans = h.counts[a].scans;
    h.advance(60_000);
    h.drive(a);
    assert_eq!(
        h.counts[a].scans, scans,
        "no rescan before the scan cadence"
    );
    h.hint(a, Hint::Retry);
    h.drive(a);
    let again = h.devices[a].engine.status(&h.gov).notices;
    assert!(
        again.len() > notices.len(),
        "retry re-parks: {again:?} vs {notices:?}"
    );
    let scans2 = h.counts[a].scans;
    h.advance(600_000);
    h.drive(a);
    assert!(
        h.counts[a].scans > scans2,
        "the cadence rescans and retries"
    );
}

#[test]
fn a_wholly_failed_round_schedules_no_post_apply_rescan() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    let b = h.add_device(true);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body"),
        Origin::Kalem,
    );
    h.settle();
    h.lock(a, "manuscript/a.md");
    h.write(
        b,
        "manuscript/a.md",
        scene("s1scene1", "body plus"),
        Origin::Kalem,
    );
    h.advance(10_000);
    h.drive(b);
    h.ping(a);
    h.advance(1_200);
    h.drive(a);
    let scans = h.counts[a].scans;
    h.advance(600_000);
    h.drive(a);
    assert_eq!(
        h.counts[a].scans,
        scans + 1,
        "no post-apply rescan after a wholly failed round"
    );
}

#[test]
fn a_swap_with_a_locked_member_unstashes_in_the_next_step() {
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    let b = h.add_device(false);
    h.write(a, "manuscript/a.md", scene("s1scene1", "a"), Origin::Kalem);
    h.write(a, "manuscript/b.md", scene("s2scene1", "b"), Origin::Kalem);
    h.advance(10_000);
    h.settle();
    let ka = h.key_of("manuscript/a.md", Some("s1scene1"));
    let kb = h.key_of("manuscript/b.md", Some("s2scene1"));
    h.lock(b, "manuscript/b.md");
    h.rename(a, "manuscript/a.md", "manuscript/tmp.md", Origin::Kalem);
    h.rename(a, "manuscript/b.md", "manuscript/a.md", Origin::Kalem);
    h.rename(a, "manuscript/tmp.md", "manuscript/b.md", Origin::Kalem);
    h.advance(31_000);
    h.drive(a);
    h.ping(b);
    h.advance(1_200);
    let mut applies = Vec::new();
    let mut terminal = false;
    for _ in 0..100 {
        let done = h.step(b);
        if let Some(crate::local::LocalOp::Apply(batch)) = h.last_local.clone()
            && applies.last() != Some(&batch)
        {
            applies.push(batch);
            if applies.len() == 1 {
                assert!(
                    h.devices[b].engine.unstash_owed,
                    "the stranded batch owes its round"
                );
            }
        }
        match done {
            Some(Step::Wait(wake)) if wake.is_none_or(|at| at <= h.at()) => {}
            Some(_) => {
                terminal = true;
                break;
            }
            None => {}
        }
    }
    assert!(terminal, "b reaches its terminal");
    assert_eq!(applies.len(), 2, "the failed batch and its unstash");
    let stash = format!(".kalem/kept/stash/{}", ka.id());
    let first: Vec<(String, String)> = applies[0]
        .ops
        .iter()
        .filter_map(|op| match op {
            ApplyOp::Rename { from, to, .. } => Some((from.clone(), to.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(
        first,
        vec![
            ("manuscript/a.md".to_owned(), stash.clone()),
            ("manuscript/b.md".to_owned(), "manuscript/a.md".to_owned()),
            (stash.clone(), "manuscript/b.md".to_owned()),
        ],
        "the failed batch is the stashed cycle: {first:?}"
    );
    let second: Vec<(String, String)> = applies[1]
        .ops
        .iter()
        .filter_map(|op| match op {
            ApplyOp::Rename { from, to, .. } => Some((from.clone(), to.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(
        second,
        vec![(stash.clone(), "manuscript/a.md".to_owned())],
        "the next step unstashes: {second:?}"
    );
    assert_eq!(applies[1].ops.len(), 1, "only the unstash");
    assert_eq!(
        h.local_files(b).get("manuscript/a.md"),
        Some(&scene("s1scene1", "a")),
        "the file is back at its path"
    );
    let parked: Vec<String> = h.devices[b]
        .engine
        .apply_failed_cooldown
        .keys()
        .cloned()
        .collect();
    assert_eq!(
        parked,
        vec!["manuscript/b.md".to_owned()],
        "the park stands on the locked path only: {parked:?}"
    );
    let park = "a file is locked or can't be written; sync retries when it changes";
    let key_notices = h.devices[b].engine.status(&h.gov).key_notices;
    for key in [&ka, &kb] {
        assert!(
            key_notices
                .iter()
                .any(|n| n.key.as_ref() == Some(key) && n.text == park),
            "the park's notice is on {key:?}: {key_notices:?}"
        );
    }
    h.devices[b].local.set_locked("manuscript/b.md", false);
    h.advance(601_000);
    h.settle();
    assert!(
        h.devices[b].engine.blocked_sources.is_empty(),
        "a done rename clears its block: {:?}",
        h.devices[b].engine.blocked_sources
    );
}

#[test]
fn a_swap_with_a_locked_member_holding_an_edit_sends_no_push_for_it() {
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    let b = h.add_device(false);
    h.write(a, "manuscript/a.md", scene("s1scene1", "a"), Origin::Kalem);
    h.write(a, "manuscript/b.md", scene("s2scene1", "b"), Origin::Kalem);
    h.advance(10_000);
    h.settle();
    let kb = h.key_of("manuscript/b.md", Some("s2scene1"));
    h.write(
        b,
        "manuscript/b.md",
        scene("s2scene1", "b edited"),
        Origin::Kalem,
    );
    h.lock(b, "manuscript/b.md");
    h.rename(a, "manuscript/a.md", "manuscript/tmp.md", Origin::Kalem);
    h.rename(a, "manuscript/b.md", "manuscript/a.md", Origin::Kalem);
    h.rename(a, "manuscript/tmp.md", "manuscript/b.md", Origin::Kalem);
    h.advance(31_000);
    h.drive(a);
    h.ping(b);
    h.advance(1_200);
    let puts_before = h.put_keys[b].len();
    let mut terminal = false;
    for _ in 0..100 {
        let done = h.step(b);
        match done {
            Some(Step::Wait(wake)) if wake.is_none_or(|at| at <= h.at()) => {}
            Some(_) => {
                terminal = true;
                break;
            }
            None => {}
        }
    }
    assert!(terminal, "b reaches its terminal");
    assert!(
        !h.put_keys[b][puts_before..].contains(&kb),
        "b sends no PUT for the locked edit: {:?}",
        h.put_keys[b][puts_before..].to_vec()
    );
    let stored = h.remote.exec(&RemoteOp::Get { key: kb.clone() });
    let Ok(crate::remote::Reply::Object { body: sealed, .. }) = stored else {
        panic!("kb is stored");
    };
    let opened = crate::vault::open(&h.keys, &kb, sealed.bytes()).expect("kb opens");
    let crate::vault::Opened::File(file) = opened else {
        panic!("kb is a file, not a tomb");
    };
    assert_eq!(
        file.meta.path, "manuscript/a.md",
        "the vault's kb object still names a.md"
    );
}

#[test]
fn a_failed_swap_batch_drops_a_push_at_the_victim_path() {
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    let b = h.add_device(false);
    h.write(a, "manuscript/a.md", scene("s1scene1", "a"), Origin::Kalem);
    h.write(a, "manuscript/b.md", scene("s2scene1", "b"), Origin::Kalem);
    h.advance(10_000);
    h.settle();
    let kb = h.key_of("manuscript/b.md", Some("s2scene1"));
    h.lock(b, "manuscript/b.md");
    h.rename(a, "manuscript/a.md", "manuscript/tmp.md", Origin::Kalem);
    h.rename(a, "manuscript/b.md", "manuscript/a.md", Origin::Kalem);
    h.rename(a, "manuscript/tmp.md", "manuscript/b.md", Origin::Kalem);
    h.advance(31_000);
    h.drive(a);
    h.ping(b);
    h.advance(1_200);
    let mut injected = false;
    let mut saw_apply = false;
    for _ in 0..50 {
        if !injected && h.devices[b].engine.plan.is_some() {
            h.devices[b].engine.queue.push_back(crate::plan::Push {
                key: kb.clone(),
                reason: crate::plan::PushReason::Edit,
                cond: crate::remote::Cond::IfMatch(crate::model::Version::new("9".to_owned())),
                path: "manuscript/a.md".to_owned(),
                blake3: None,
                size: None,
                ident: None,
                base: None,
            });
            injected = true;
        }
        let done = h.step(b);
        if injected && let Some(crate::local::LocalOp::Apply(_)) = h.last_local.clone() {
            saw_apply = true;
            break;
        }
        if done.is_some() {
            break;
        }
    }
    assert!(injected, "b planned before its apply");
    assert!(saw_apply, "b ran the failed batch");
    assert!(
        h.devices[b].engine.queue.is_empty(),
        "a push at the victim's path drops with its failed hop: {:?}",
        h.devices[b].engine.queue
    );
}

#[test]
fn a_stranded_stash_with_a_blocked_persist_wakes_past_now() {
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    let b = h.add_device(false);
    h.write(a, "manuscript/a.md", scene("s1scene1", "a"), Origin::Kalem);
    h.write(a, "manuscript/b.md", scene("s2scene1", "b"), Origin::Kalem);
    h.advance(10_000);
    h.settle();
    h.lock(b, "manuscript/b.md");
    h.rename(a, "manuscript/a.md", "manuscript/tmp.md", Origin::Kalem);
    h.rename(a, "manuscript/b.md", "manuscript/a.md", Origin::Kalem);
    h.rename(a, "manuscript/tmp.md", "manuscript/b.md", Origin::Kalem);
    h.advance(31_000);
    h.drive(a);
    h.ping(b);
    h.advance(1_200);
    let mut saw_apply = false;
    for _ in 0..50 {
        let done = h.step(b);
        if let Some(crate::local::LocalOp::Apply(_)) = h.last_local.clone()
            && !saw_apply
        {
            saw_apply = true;
            h.fail_persist[b] = 1;
        }
        if saw_apply && h.devices[b].engine.persist_blocked {
            break;
        }
        if done.is_some() {
            break;
        }
    }
    assert!(saw_apply, "b ran the stranded batch");
    assert!(
        h.devices[b].engine.persist_blocked,
        "the post-apply persist failed"
    );
    assert!(
        h.devices[b].engine.unstash_owed,
        "the stranded batch owes its round"
    );
    let wake = h.devices[b].engine.wake(h.at(), &h.gov);
    let at = h.at();
    assert!(
        wake.is_some_and(|w| w > at),
        "an owed round behind a blocked persist wakes past now: {wake:?} at {at:?}"
    );
}

#[test]
fn a_failed_apply_clears_the_stale_row_it_parks() {
    let bind = Binding {
        remote_project_id: Some("p1".to_owned()),
        first_sync: false,
    };
    let mut engine = Engine::new(
        fresh_state("daaaaaaa"),
        0,
        vault_keys(),
        bind,
        MemRemote::hosted().caps(),
        config("1.0.0"),
    )
    .expect("conditions honoured");
    let now = crate::model::Millis::from_u64(1_000_000);
    engine.sched.scan_started(now);
    engine.sched.note_stale("manuscript/a.md");
    engine.sched.note_stale("manuscript/a.md");
    assert!(
        engine.sched.scan_due(now),
        "two stales arm a rescan before the failure"
    );
    let mut plan = crate::plan::Plan::empty(Default::default());
    plan.apply.ops = vec![ApplyOp::Write {
        path: "manuscript/a.md".to_owned(),
        bytes: crate::remote::Body::inline(vec![]),
        expect: Expect::Absent,
    }];
    let key = engine
        .keys
        .key_of("manuscript/a.md", &crate::model::IdentOf::NoId);
    plan.owners.push(crate::plan::types::OpOwners::File(
        crate::plan::types::OpKeys::single(&key),
    ));
    engine.plan = Some(plan);
    engine.complete_apply(
        now,
        vec![crate::local::Outcome::Failed(
            crate::local::LocalFail::Locked,
        )],
    );
    assert!(
        engine.apply_failed_cooldown.contains_key("manuscript/a.md"),
        "the failed path parks"
    );
    assert!(
        !engine.sched.scan_due(now),
        "the parked row no longer forces rounds"
    );
}

#[test]
fn a_partly_applied_batch_keeps_its_failed_key_s_record() {
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    let b = h.add_device(false);
    h.settle();
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body"),
        Origin::Kalem,
    );
    h.advance(11_000);
    h.settle();
    h.ping(b);
    h.advance(1_200);
    h.settle();
    assert!(
        h.local_files(b).contains_key("manuscript/a.md"),
        "b downloads first"
    );
    h.rename(a, "manuscript/a.md", "manuscript/b.md", Origin::Kalem);
    h.write(
        a,
        "manuscript/b.md",
        scene("s1scene1", "edited"),
        Origin::Kalem,
    );
    h.advance(31_000);
    h.settle();
    h.ping(b);
    h.advance(1_200);
    let batch = h.apply_prefix_without_finish(b, 1);
    let renamed = match &batch.ops[..] {
        [
            ApplyOp::Rename { from, to, expect },
            ApplyOp::Write { path, .. },
        ] if from == "manuscript/a.md" && to == "manuscript/b.md" && path == to => *expect,
        other => panic!("a rename, then its write, not {other:?}"),
    };
    h.lock(b, "manuscript/b.md");
    let rest = crate::local::ApplyBatch {
        first_sync_prior: Default::default(),
        checkpoint: batch.checkpoint,
        ops: batch.ops[1..].to_vec(),
        opaque: batch.opaque.clone(),
    };
    let reply = h.devices[b].local.exec(&crate::local::LocalOp::Apply(rest));
    assert!(
        matches!(
            &reply,
            Ok(crate::local::LocalReply::Applied(outs))
                if matches!(outs[..], [crate::local::Outcome::Failed(_)])
        ),
        "the write fails on the lock, got {reply:?}"
    );
    let at = h.at();
    h.devices[b].engine.finish(
        at,
        crate::engine::Done::Local(Ok(crate::local::LocalReply::Applied(vec![
            crate::local::Outcome::Done(Some(renamed)),
            crate::local::Outcome::Failed(crate::local::LocalFail::Locked),
        ]))),
    );
    let key = h.key_of("manuscript/b.md", Some("s1scene1"));
    assert!(
        h.devices[b].engine.state.applying.contains_key(&key),
        "the key's record outlives the failed write: its rename ran"
    );
    h.rename(a, "manuscript/b.md", "manuscript/a.md", Origin::Kalem);
    h.advance(11_000);
    h.drive(a);
    h.ping(b);
    h.advance(1_200);
    h.settle();
    h.devices[b].local.set_locked("manuscript/b.md", false);
    h.advance(601_000);
    h.settle();
    let remote = h.remote_files();
    assert!(
        remote.contains_key("manuscript/a.md") && !remote.contains_key("manuscript/b.md"),
        "A's move back stands on R, got {:?}",
        remote.keys().collect::<Vec<_>>()
    );
    let files = h.local_files(b);
    assert_eq!(
        files.get("manuscript/a.md"),
        Some(&scene("s1scene1", "edited")),
        "B follows to A's path with A's edit, got {:?}",
        files.keys().collect::<Vec<_>>()
    );
}

#[test]
fn an_unopenable_vanish_parks_until_a_new_change() {
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body"),
        Origin::Kalem,
    );
    h.advance(11_000);
    h.settle();
    assert_eq!(h.counts[a].puts, 1, "the scene uploads");
    let key = h.key_of("manuscript/a.md", Some("s1scene1"));
    let listed = h.remote.exec(&RemoteOp::List {
        prefix: crate::remote::Prefix::F,
        after: None,
    });
    let Ok(crate::remote::Reply::Listed { items, .. }) = listed else {
        panic!("the listing lists");
    };
    let current = items.first().expect("one file").version.clone();
    let body = scene("s1scene1", "body plus");
    let meta = crate::meta::FileMeta {
        path: "manuscript/a.md".to_owned(),
        stamp: crate::model::Stamp {
            counter: 99,
            device: device("dbbbbbbb"),
        },
        base: None,
        size: body.len() as u64,
        blake3: crate::model::B3::of(&body),
        deflate: false,
        blob: None,
        ident: crate::model::Ident::parse("s1scene1"),
        rule: 1,
    };
    let other_pk =
        crate::crypto::secret::ProjectKey::from_bytes(zeroize::Zeroizing::new([0x6bu8; 32]));
    let other = crate::vault::VaultKeys {
        rpid: "b".repeat(26),
        content: crate::crypto::derive::content_key(&other_pk),
        name: crate::crypto::derive::name_key(&other_pk),
        blob: crate::crypto::derive::blob_key(&other_pk),
        ident: crate::crypto::derive::ident_key(&other_pk),
    };
    let sealed = crate::vault::seal_file(&other, &key, &meta, &body).expect("the fixture seals");
    let stored = h.remote.exec(&RemoteOp::Put {
        epoch: None,
        key: key.clone(),
        cond: crate::remote::Cond::IfMatch(current),
        body: sealed,
    });
    assert!(
        matches!(
            stored,
            Ok(crate::remote::Reply::Stored {
                version: Some(_),
                ..
            })
        ),
        "the unopenable version plants"
    );
    h.delete(a, "manuscript/a.md", Origin::Kalem);
    h.advance(11_000);
    h.drive(a);
    h.drive(a);
    assert_eq!(h.counts[a].puts, 2, "the tomb pushes once, then holds");
    let scans = h.counts[a].scans;
    h.advance(61_000);
    h.drive(a);
    h.advance(61_000);
    h.drive(a);
    assert_eq!(
        h.counts[a].scans,
        scans,
        "the held vanish starts no round, got {} scans over two passes",
        h.counts[a].scans - scans
    );
    assert_eq!(h.counts[a].puts, 2, "still no second tomb");
}

#[test]
fn an_external_id_rewrite_holds_past_a_newer_version_of_the_old_key() {
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    let b = h.add_device(false);
    h.write(a, "research/n.md", scene("s1scene1", "body"), Origin::Kalem);
    h.advance(11_000);
    h.settle();
    assert_eq!(h.counts[a].puts, 1, "the scene uploads");
    let rewritten = scene("s2scene2", "body");
    h.write(a, "research/n.md", rewritten.clone(), Origin::Other);
    h.advance(11_000);
    h.settle();
    let puts_a = h.counts[a].puts;
    assert_eq!(puts_a, 1, "the rewrite pushes nothing: both keys hold");
    h.write(
        b,
        "research/n.md",
        scene("s1scene1", "body by b"),
        Origin::Kalem,
    );
    h.advance(11_000);
    h.settle();
    h.ping(a);
    h.advance(2_000);
    h.settle();
    h.write(
        a,
        "research/m.md",
        scene("s3scene3", "other"),
        Origin::Kalem,
    );
    h.advance(11_000);
    h.settle();
    assert_eq!(
        h.local_files(a).get("research/n.md"),
        Some(&rewritten),
        "the newer version is not written over the rewritten file"
    );
    let (scans, puts_a) = (h.counts[a].scans, h.counts[a].puts);
    for _ in 0..3 {
        h.advance(61_000);
        h.drive(a);
    }
    assert_eq!(
        h.counts[a].scans,
        scans,
        "the held rewrite starts no round, got {} scans over three passes",
        h.counts[a].scans - scans
    );
    assert_eq!(h.counts[a].puts, puts_a, "no push either");
}

#[test]
fn a_held_key_s_notice_reaches_the_status_and_clears_with_the_hold() {
    let text = "another program rewrote the id line";
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    h.write(a, "research/n.md", scene("s1scene1", "body"), Origin::Kalem);
    h.advance(11_000);
    h.settle();
    assert_eq!(h.counts[a].puts, 1, "the scene uploads");
    assert!(
        h.devices[a].engine.status(&h.gov).key_notices.is_empty(),
        "nothing held yet"
    );
    h.write(a, "research/n.md", scene("s2scene2", "body"), Origin::Other);
    h.advance(11_000);
    h.poll(a);
    h.settle();
    h.advance(61_000);
    h.settle();
    let status = h.devices[a].engine.status(&h.gov);
    let held: Vec<_> = status
        .key_notices
        .iter()
        .filter(|n| n.text == text)
        .collect();
    assert!(
        !held.is_empty() && held.iter().all(|n| n.key.is_some()),
        "the hold's notice reaches the status with its key: {:?}",
        status.key_notices
    );
    let mut seen = std::collections::BTreeSet::new();
    assert!(
        status
            .key_notices
            .iter()
            .all(|n| seen.insert((n.key.clone(), n.text.clone()))),
        "deduped by key and text: {:?}",
        status.key_notices
    );
    assert!(
        !status.notices.iter().any(|n| n.text == text),
        "the round notices stay the engine's own: {:?}",
        status.notices
    );
    h.write(
        a,
        "research/n.md",
        scene("s1scene1", "body, fixed"),
        Origin::Kalem,
    );
    h.advance(11_000);
    h.settle();
    assert_eq!(h.counts[a].puts, 2, "the fixed scene pushes its edit");
    let after = h.devices[a].engine.status(&h.gov).key_notices;
    assert!(
        !after.iter().any(|n| n.text == text),
        "the notice clears once the hold ends: {after:?}"
    );
}

#[test]
fn a_frontmatter_broken_while_closed_keeps_its_key() {
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    h.write(a, "research/n.md", scene("s1scene1", "body"), Origin::Kalem);
    h.advance(11_000);
    h.settle();
    assert_eq!(h.counts[a].puts, 1, "the scene uploads");
    let old = h.key_of("research/n.md", Some("s1scene1"));
    h.write(
        a,
        "research/n.md",
        b"~~~\nid: s1scene1\n~~~\nbody\nmore words\n".to_vec(),
        Origin::Other,
    );
    h.crash(a);
    h.advance(11_000);
    h.settle();
    h.advance(11_000);
    h.settle();
    assert!(
        h.put_keys[a].iter().all(|key| *key == old),
        "only the old key is pushed: no claim of the minted id, no tomb: {:?}",
        h.put_keys[a]
    );
    let remote = h.remote_files();
    let synced = remote
        .get("research/n.md")
        .expect("the scene stays on the vault");
    assert!(
        synced.windows(10).any(|w| w == b"more words"),
        "the edit reaches the vault under the old key"
    );
    assert_eq!(remote.len(), 1, "one scene: {:?}", remote.keys());
    let local = h.devices[a]
        .local
        .get("research/n.md")
        .expect("the file stays");
    assert!(
        local.starts_with(b"---\nid: s1scene1\n---\n"),
        "the old id is back: {:?}",
        String::from_utf8_lossy(local)
    );
}

#[test]
fn a_received_opaque_file_placed_in_scope_stays_plain() {
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    let b = h.add_device(false);
    h.write(
        a,
        "manuscript/ch1/a.md",
        scene("s1scene1", "one"),
        Origin::Kalem,
    );
    let plain = b"no id line here\n".to_vec();
    h.write(a, "Manuscript/ch1/x.md", plain.clone(), Origin::Other);
    h.advance(11_000);
    h.settle();
    assert_eq!(h.counts[a].puts, 2, "both files upload");
    let x = h.key_of("Manuscript/ch1/x.md", None);
    h.ping(b);
    h.advance(2_000);
    h.settle();
    for _ in 0..4 {
        h.advance(61_000);
        h.ping_all();
        h.settle();
    }
    for dev in [a, b] {
        let held: Vec<String> = h.devices[dev]
            .local
            .list_prefix("")
            .into_iter()
            .filter(|path| path.ends_with("x.md"))
            .collect();
        assert!(
            !held.is_empty()
                && held
                    .iter()
                    .all(|path| h.devices[dev].local.get(path) == Some(plain.as_slice())),
            "device {dev} keeps the received file plain: {held:?}"
        );
    }
    for dev in [a, b] {
        assert!(
            h.put_keys[dev]
                .iter()
                .all(|key| *key == x || *key == h.key_of("manuscript/ch1/a.md", Some("s1scene1"))),
            "device {dev} pushes only the two keys: {:?}",
            h.put_keys[dev]
        );
    }
    let remote = h.remote_files();
    assert_eq!(
        remote.len(),
        2,
        "two files on the vault: {:?}",
        remote.keys()
    );
    assert!(
        remote.values().any(|bytes| *bytes == plain),
        "the vault keeps the file plain"
    );
}

#[test]
fn an_own_id_less_file_the_layout_places_in_scope_stays_plain() {
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    h.write(
        a,
        "manuscript/ch1/a.md",
        scene("s1scene1", "one"),
        Origin::Kalem,
    );
    let plain = b"no id line here\n".to_vec();
    h.write(a, "Manuscript/ch1/x.md", plain.clone(), Origin::Other);
    h.advance(11_000);
    h.settle();
    assert_eq!(h.counts[a].puts, 2, "both files upload");
    let x = h.key_of("Manuscript/ch1/x.md", None);
    for _ in 0..4 {
        h.advance(61_000);
        h.ping(a);
        h.settle();
    }
    let files: Vec<String> = h.devices[a]
        .local
        .list_prefix("")
        .into_iter()
        .filter(|path| path.ends_with("x.md"))
        .collect();
    assert!(
        !files.is_empty()
            && files
                .iter()
                .all(|path| h.devices[a].local.get(path) == Some(plain.as_slice())),
        "the placed file stays plain: {files:?}"
    );
    assert!(
        h.put_keys[a]
            .iter()
            .all(|key| *key == x || *key == h.key_of("manuscript/ch1/a.md", Some("s1scene1"))),
        "only the two keys push: {:?}",
        h.put_keys[a]
    );
    let remote = h.remote_files();
    assert_eq!(
        remote.len(),
        2,
        "two files on the vault: {:?}",
        remote.keys()
    );
}

#[test]
fn a_plan_s_key_notices_keep_one_of_each_and_drop_the_keyless() {
    use crate::plan::{KeyKind, Notice};
    let one = Some(crate::model::Key::parse(&format!("f/{}", "a".repeat(26))).expect("a key"));
    let two = Some(crate::model::Key::parse(&format!("f/{}e", "a".repeat(25))).expect("a key"));
    let notices = vec![
        Notice::new(one.clone(), KeyKind::HeldRewrite, "held".to_owned()),
        Notice::new(None, KeyKind::FirstSyncInfo, "first sync asks".to_owned()),
        Notice::new(two.clone(), KeyKind::HeldRewrite, "held".to_owned()),
        Notice::new(one.clone(), KeyKind::HeldRewrite, "held".to_owned()),
        Notice::new(one.clone(), KeyKind::ClaimWaitsLayout, "waits".to_owned()),
    ];
    assert_eq!(
        Engine::plan_key_notices(&notices),
        vec![
            Notice::new(one.clone(), KeyKind::HeldRewrite, "held".to_owned()),
            Notice::new(two, KeyKind::HeldRewrite, "held".to_owned()),
            Notice::new(one, KeyKind::ClaimWaitsLayout, "waits".to_owned()),
        ]
    );
}

#[test]
fn the_rescan_after_a_batch_carries_the_batch_s_opaque_set() {
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    h.write(
        a,
        "manuscript/ch1/a.md",
        scene("s1scene1", "one"),
        Origin::Kalem,
    );
    h.settle();
    let held = crate::model::B3::of(b"no id line here\n");
    let at = "manuscript/CH1/x.md".to_owned();
    let engine = &mut h.devices[a].engine;
    assert!(
        !engine.scan_opaque().contains_key(&at),
        "the state's set misses the batch's spelling"
    );
    engine.opaque_after =
        std::collections::BTreeMap::from([(at.clone(), std::collections::BTreeSet::from([held]))]);
    assert!(
        engine
            .scan_opaque()
            .get(&at)
            .is_some_and(|hashes| hashes.contains(&held)),
        "the rescan holds the file where the batch wrote it"
    );
    h.write(
        a,
        "manuscript/ch1/a.md",
        scene("s1scene1", "two"),
        Origin::Kalem,
    );
    h.advance(11_000);
    h.settle();
    assert!(
        !h.devices[a].engine.scan_opaque().contains_key(&at),
        "the next plan's set replaces it"
    );
}

#[test]
fn a_replaced_file_retires_its_remembered_adoption_report() {
    for hosted in [true, false] {
        let mut h = Harness::new(hosted);
        let a = h.add_device(false);
        let path = "manuscript/locked/locked.md";
        let opaque = b"---\ntitle: Locked\n---\nHeld.\n".to_vec();
        h.write(a, path, opaque.clone(), Origin::Kalem);
        h.lock(a, path);
        h.advance(11_000);
        h.settle();
        let oid = h.key_of(path, None);
        assert!(
            h.saved_state(a).entries.contains_key(&oid),
            "hosted={hosted}: the locked file synced opaque"
        );
        let edited = b"---\ntitle: Locked\n---\nHeld.\nMore.\n".to_vec();
        h.write(a, path, edited.clone(), Origin::Other);
        h.devices[a].local.set_locked(path, false);
        for _ in 0..10 {
            h.remote.delay_write(1_000_000);
        }
        h.advance(601_000);
        h.poll(a);
        h.ping(a);
        h.drive(a);
        let adopted = h.devices[a].local.get(path).expect("the adoptee").to_vec();
        let id1 = crate::sim::sim_id_line(path, &adopted).expect("the adoptee carries its id");
        let stale_key = h.key_of(path, Some(id1.as_str()));
        assert_eq!(
            h.remote_files().get(path),
            Some(&opaque),
            "hosted={hosted}: the adopting round landed nothing"
        );
        let saved = h.saved_state(a);
        assert!(
            saved.adopted_reports.len() == 1
                && saved
                    .adopted_reports
                    .get(path)
                    .is_some_and(|report| { report.id == id1.as_str() && report.path == path }),
            "hosted={hosted}: the adopting round persists its report"
        );
        let hand = b"---\nid: s1hand11\ntitle: Locked\n---\nHeld.\nMore.\n".to_vec();
        h.write(a, path, hand.clone(), Origin::Other);
        h.advance(601_000);
        h.poll(a);
        h.ping(a);
        h.drive(a);
        assert!(
            !h.put_keys[a].contains(&stale_key),
            "hosted={hosted}: the stale report names nothing"
        );
        assert!(
            h.devices[a].engine.state.adopted_reports.is_empty(),
            "hosted={hosted}: the replaced file retires its report"
        );
        h.remote.heal();
        let mut landed = false;
        for _ in 0..8 {
            h.advance(11_000);
            h.drive(a);
            let saved = h.saved_state(a);
            if saved
                .entries
                .get(&oid)
                .is_some_and(|entry| matches!(entry.base, crate::state::Base::Tomb))
            {
                landed = true;
                break;
            }
        }
        assert!(landed, "hosted={hosted}: the old key tombs at rest");
        assert!(
            !h.put_keys[a].contains(&stale_key),
            "hosted={hosted}: the stale report never pushed"
        );
        assert!(
            h.devices[a].engine.state.adopted_reports.is_empty(),
            "hosted={hosted}: the acted-on report retires with its entry"
        );
        let ended = h.local_files(a).get(path).cloned().expect("the scene");
        assert_eq!(
            h.remote_files().get(path),
            Some(&ended),
            "hosted={hosted}: the vault ends on the replacement bytes"
        );
        assert!(
            !h.local_files(a)
                .contains_key("manuscript/locked/locked-2.md"),
            "hosted={hosted}: the replacement keeps its name"
        );
    }
}

#[test]
fn a_case_insensitive_device_places_its_minority_spelling() {
    use crate::sim::local::{MemLocal, MemLocalConfig};
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    h.devices[a].local = MemLocal::new(MemLocalConfig {
        seed: 100,
        case_insensitive: true,
        history: true,
        project_id: Some("p1".to_owned()),
    });
    let ka = h.key_of("x.md", Some("a1scene1"));
    let kb = h.key_of("x.md", Some("b1scene1"));
    assert_ne!(ka, kb, "two keys claim the fold");
    let (mine_id, plant_id, plant_key) = if ka < kb {
        ("b1scene1", "a1scene1", ka)
    } else {
        ("a1scene1", "b1scene1", kb)
    };
    let body = scene(mine_id, "a");
    h.write(a, "manuscript/ch1/x.md", body.clone(), Origin::Kalem);
    h.advance(11_000);
    h.settle();
    assert_eq!(h.counts[a].puts, 1, "a's scene uploads");
    h.plant_file(
        &plant_key,
        "manuscript/CH1/other.md",
        crate::model::Ident::parse(plant_id),
        scene(plant_id, "b"),
    );
    h.ping(a);
    h.advance(1_200);
    h.settle();
    h.advance(61_000);
    h.ping(a);
    h.advance(1_200);
    h.settle();
    assert_eq!(h.counts[a].puts, 2, "the placement push goes");
    let remote = h.remote_files();
    assert_eq!(
        remote.get("manuscript/CH1/x.md").expect("placed"),
        &body,
        "the vault spells CH1"
    );
    assert!(
        !remote.contains_key("manuscript/ch1/x.md"),
        "no ch1 straggler stands"
    );
    assert!(
        h.local_files(a).contains_key("manuscript/ch1/x.md"),
        "the disk keeps its spelling"
    );
}

#[test]
fn a_case_only_folder_rename_on_an_insensitive_disk_sends_nothing() {
    use crate::sim::local::{MemLocal, MemLocalConfig};
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    h.devices[a].local = MemLocal::new(MemLocalConfig {
        seed: 100,
        case_insensitive: true,
        history: true,
        project_id: Some("p1".to_owned()),
    });
    h.write(
        a,
        "manuscript/ch1/x.md",
        scene("u8scene1", "a"),
        Origin::Kalem,
    );
    h.advance(11_000);
    h.settle();
    assert_eq!(h.counts[a].puts, 1, "a's scene uploads");
    let at = h.at();
    h.devices[a]
        .local
        .rename_folder(at, "manuscript/ch1", "manuscript/CH1", Origin::Kalem);
    h.advance(11_000);
    h.settle();
    assert_eq!(h.counts[a].puts, 1, "the respell sends nothing");
    let remote = h.remote_files();
    assert!(
        remote.contains_key("manuscript/ch1/x.md"),
        "the vault keeps ch1"
    );
    assert!(
        !remote.contains_key("manuscript/CH1/x.md"),
        "no CH1 object lands"
    );
}

#[test]
fn seal_sends_a_case_only_place_but_drops_a_case_only_edit() {
    use crate::local::{LocalEntry, LocalView};
    use crate::meta::FileMeta;
    use crate::model::{B3, Ident, IdentOf, Stamp, Version};
    use crate::plan::{Push, PushReason, RemoteObject, RemoteView};
    use crate::remote::Cond;
    use crate::state::Base;
    use std::collections::BTreeMap;
    let keys = vault_keys();
    let ka = keys.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("a1scene1").expect("an id")),
    );
    let kb = keys.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("b1scene1").expect("an id")),
    );
    assert_ne!(ka, kb, "two keys");
    let (mine, mine_id, other_id, other_key) = if ka < kb {
        (kb.clone(), "b1scene1", "a1scene1", ka.clone())
    } else {
        (ka.clone(), "a1scene1", "b1scene1", kb.clone())
    };
    let bytes = scene(mine_id, "a");
    let hash = B3::of(&bytes);
    let version = Version::new("1".to_owned());
    let stamp = Stamp {
        counter: 1,
        device: device("devaaaaa"),
    };
    let mut engine = bare_engine();
    engine.state.entries.insert(
        mine.clone(),
        crate::state::Entry {
            path: "manuscript/ch1/x.md".to_owned(),
            version: version.clone(),
            stamp: stamp.clone(),
            base: Base::Live {
                blake3: hash,
                size: bytes.len() as u64,
            },
            ident: Ident::parse(mine_id),
            sealed_size: None,
        },
    );
    engine.local_view = Some(LocalView {
        files: BTreeMap::from([(
            "manuscript/ch1/x.md".to_owned(),
            LocalEntry {
                size: bytes.len() as u64,
                blake3: Some(hash),
                ident: IdentOf::Id(Ident::parse(mine_id).expect("an id")),
            },
        )]),
        stashes: BTreeMap::new(),
        project_id: None,
        complete: true,
        case_insensitive: true,
        adopted: Vec::new(),
    });
    let other_bytes = scene(other_id, "b");
    engine.remote_view = RemoteView {
        objects: BTreeMap::from([(
            other_key,
            RemoteObject::File {
                version: Version::new("1".to_owned()),
                meta: FileMeta {
                    path: "manuscript/CH1/other.md".to_owned(),
                    stamp: Stamp {
                        counter: 1,
                        device: device("dbbbbbbb"),
                    },
                    base: None,
                    size: other_bytes.len() as u64,
                    blake3: B3::of(&other_bytes),
                    deflate: false,
                    blob: None,
                    ident: Ident::parse(other_id),
                    rule: 1,
                },
                content: other_bytes,
            },
        )]),
        complete: true,
    };
    for (reason, goes) in [(PushReason::Place, true), (PushReason::Edit, false)] {
        let mut sending = super::Sending {
            epoch: None,
            observed_change: 0,
            push: Push {
                key: mine.clone(),
                reason,
                cond: Cond::IfMatch(version.clone()),
                path: "manuscript/CH1/x.md".to_owned(),
                blake3: Some(hash),
                size: Some(bytes.len() as u64),
                ident: Ident::parse(mine_id),
                base: Some(stamp.clone()),
            },
            local_path: "manuscript/ch1/x.md".to_owned(),
            bytes: bytes.clone(),
            read: true,
            sent_path: String::new(),
            blob_bid: None,
            blob_done: true,
            sealed: None,
            sealed_is_blob: false,
            stamp: None,
            commit_emitted: false,
            after_412: None,
            upload: None,
        };
        assert_eq!(
            engine.seal_checks(&mut sending),
            goes,
            "{reason:?} with a case-only dir difference"
        );
        assert_eq!(
            sending.sent_path, "manuscript/CH1/x.md",
            "{reason:?} sends at the layout spelling"
        );
    }
}

#[test]
fn notice_homes_match_appendix_b() {
    use crate::engine::RoundKind;
    use crate::plan::{Home, KeyKind};
    assert_eq!(RoundKind::StaleVersion.home(), Home::LogOnly);
    assert_eq!(RoundKind::OldCopy.home(), Home::LogOnly);
    assert_eq!(RoundKind::Fetch412.home(), Home::LogOnly);
    assert_eq!(RoundKind::KeyMissedFetch.home(), Home::LogOnly);
    assert_eq!(RoundKind::FileStaleRescan.home(), Home::LogOnly);
    assert_eq!(RoundKind::LostWriteResend.home(), Home::LogOnly);
    assert_eq!(RoundKind::PushFailedRetry.home(), Home::LogOnly);
    assert_eq!(RoundKind::ApplyFailedRetry.home(), Home::LogOnly);
    assert_eq!(RoundKind::SealFailed.home(), Home::LogOnly);
    assert_eq!(RoundKind::FailedApply.home(), Home::Row);
    assert_eq!(RoundKind::EdgePaused.home(), Home::Pill);
    assert_eq!(RoundKind::WritesParked413.home(), Home::Row);
    assert_eq!(RoundKind::ReadsParkedUpdate.home(), Home::RowAndPill);
    assert_eq!(RoundKind::RelistPause.home(), Home::PillAndScreen);
    assert_eq!(KeyKind::HeldRewrite.home(), Home::Row);
    assert_eq!(KeyKind::HeldRewriteOwn.home(), Home::Row);
    assert_eq!(KeyKind::BrokenLocal.home(), Home::Row);
    assert_eq!(KeyKind::Unparseable.home(), Home::Row);
    assert_eq!(KeyKind::RepairedFromVault.home(), Home::Toast);
    assert_eq!(KeyKind::UnsafeName.home(), Home::Row);
    assert_eq!(KeyKind::CaseTwins.home(), Home::Row);
    assert_eq!(KeyKind::FolderMerge.home(), Home::Row);
    assert_eq!(KeyKind::RenamedToFree.home(), Home::Row);
    assert_eq!(KeyKind::CaseFolder.home(), Home::Row);
    assert_eq!(KeyKind::HeldNormaliser.home(), Home::Row);
    assert_eq!(KeyKind::LockedPath.home(), Home::Row);
    assert_eq!(KeyKind::UnreadableFile.home(), Home::Row);
    assert_eq!(KeyKind::FrozenBehindHeld.home(), Home::Row);
    assert_eq!(KeyKind::OccupiedTarget.home(), Home::Row);
    assert_eq!(KeyKind::ClaimWaitsHeld.home(), Home::Row);
    assert_eq!(KeyKind::MergeWaitsHeld.home(), Home::Row);
    assert_eq!(KeyKind::RenameWaitsHeld.home(), Home::Row);
    assert_eq!(KeyKind::Unplaced.home(), Home::Row);
    assert_eq!(KeyKind::Deferred.home(), Home::Row);
    assert_eq!(KeyKind::Shadowed.home(), Home::Row);
    assert_eq!(KeyKind::Unopenable.home(), Home::Row);
    assert_eq!(KeyKind::BlobParked.home(), Home::Row);
    assert_eq!(KeyKind::ParkedSendsNothing.home(), Home::LogOnly);
    assert_eq!(KeyKind::DifferentBook.home(), Home::Sheet);
    assert_eq!(KeyKind::RemoteLostObject.home(), Home::Sheet);
    assert_eq!(KeyKind::KeptFileWaitsBytes.home(), Home::Sheet);
    assert_eq!(KeyKind::StashToKept.home(), Home::Row);
    assert_eq!(KeyKind::EditBeatDelete.home(), Home::LogOnly);
    assert_eq!(KeyKind::KeptOverDelete.home(), Home::LogOnly);
    assert_eq!(KeyKind::KeptOursCopy.home(), Home::LogOnly);
    assert_eq!(KeyKind::KeptSynced.home(), Home::LogOnly);
    assert_eq!(KeyKind::KeptOldId.home(), Home::LogOnly);
    assert_eq!(KeyKind::ClaimWaitsLayout.home(), Home::LogOnly);
    assert_eq!(KeyKind::RenameWaitsKey.home(), Home::LogOnly);
    assert_eq!(KeyKind::MergeWaitsBytes.home(), Home::LogOnly);
    assert_eq!(KeyKind::MergeWaitsParked.home(), Home::LogOnly);
    assert_eq!(KeyKind::DeleteWaitsBehind.home(), Home::LogOnly);
    assert_eq!(KeyKind::ContradictedWaitsFetch.home(), Home::LogOnly);
    assert_eq!(KeyKind::StashHome.home(), Home::LogOnly);
    assert_eq!(KeyKind::PlacedAfterGrace.home(), Home::LogOnly);
    assert_eq!(KeyKind::IdentJoined.home(), Home::LogOnly);
    assert_eq!(KeyKind::UploadedAgain.home(), Home::LogOnly);
    assert_eq!(KeyKind::FirstSyncInfo.home(), Home::FirstSyncLine);
    assert_eq!(KeyKind::OldCopy.home(), Home::LogOnly);
    assert_eq!(KeyKind::FailedApply.home(), Home::Row);
    assert_eq!(KeyKind::NeedsUpdate.home(), Home::Row);
}

#[test]
fn held_rewrite_kind_splits_by_origin() {
    use crate::plan::{KeyKind, held_rewrite_kind};
    use crate::sched::SchedOrigin;
    assert_eq!(
        held_rewrite_kind(SchedOrigin::Kalem),
        KeyKind::HeldRewriteOwn
    );
    assert_eq!(held_rewrite_kind(SchedOrigin::Other), KeyKind::HeldRewrite);
    assert_eq!(
        held_rewrite_kind(SchedOrigin::Unknown),
        KeyKind::HeldRewrite
    );
}

#[test]
fn another_program_rewrite_hold_reports_held_rewrite() {
    use crate::plan::KeyKind;
    let text = "another program rewrote the id line";
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    h.write(a, "research/n.md", scene("s1scene1", "body"), Origin::Kalem);
    h.advance(11_000);
    h.settle();
    h.write(a, "research/n.md", scene("s2scene2", "body"), Origin::Other);
    h.advance(11_000);
    h.poll(a);
    h.settle();
    h.advance(61_000);
    h.settle();
    let status = h.devices[a].engine.status(&h.gov);
    let held: Vec<_> = status
        .key_notices
        .iter()
        .filter(|n| n.text == text)
        .collect();
    assert!(
        !held.is_empty(),
        "the hold stands: {:?}",
        status.key_notices
    );
    assert!(
        held.iter().all(|n| n.kind == KeyKind::HeldRewrite),
        "every rewrite hold reports HeldRewrite: {:?}",
        status.key_notices
    );
}

#[test]
fn a_kalem_id_rewrite_is_a_key_change_not_a_hold() {
    let text = "another program rewrote the id line";
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    h.write(a, "research/n.md", scene("s1scene1", "body"), Origin::Kalem);
    h.advance(11_000);
    h.settle();
    assert_eq!(h.counts[a].puts, 1, "the scene uploads");
    h.write(a, "research/n.md", scene("s2scene2", "body"), Origin::Kalem);
    h.advance(11_000);
    h.settle();
    h.advance(61_000);
    h.settle();
    let status = h.devices[a].engine.status(&h.gov);
    assert!(
        !status.key_notices.iter().any(|n| n.text == text),
        "no rewrite hold for a Kalem edit: {:?}",
        status.key_notices
    );
    assert!(
        h.counts[a].puts > 1,
        "the key change pushes, got {} puts",
        h.counts[a].puts
    );
}

#[test]
fn status_stage_idles_at_wait() {
    use crate::engine::RoundStage;
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body"),
        Origin::Kalem,
    );
    h.advance(11_000);
    assert!(h.step(a).is_none(), "a round starts for the new file");
    assert!(
        !matches!(h.devices[a].engine.status(&h.gov).stage, RoundStage::Idle),
        "a running round is off Idle"
    );
    h.settle();
    assert_eq!(
        h.devices[a].engine.status(&h.gov).stage,
        RoundStage::Idle,
        "a waited drive idles"
    );
}

#[test]
fn status_counts_count_key_notices_by_home() {
    use crate::plan::Home;
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    h.write(a, "research/n.md", scene("s1scene1", "body"), Origin::Kalem);
    h.advance(11_000);
    h.settle();
    assert!(
        h.devices[a].engine.status(&h.gov).counts.is_empty(),
        "nothing held, nothing counted"
    );
    h.write(a, "research/n.md", scene("s2scene2", "body"), Origin::Other);
    h.advance(11_000);
    h.poll(a);
    h.settle();
    h.advance(61_000);
    h.settle();
    let status = h.devices[a].engine.status(&h.gov);
    assert!(
        !status.key_notices.is_empty(),
        "the hold stands: {:?}",
        status.key_notices
    );
    let row_keys: std::collections::BTreeSet<_> = status
        .key_notices
        .iter()
        .filter(|n| n.kind.home() == Home::Row)
        .map(|n| n.key.clone())
        .collect();
    assert_eq!(
        status.counts.get(&Home::Row),
        Some(&(row_keys.len() as u64)),
        "every held file counts once as a row: {:?}",
        status.key_notices
    );
    assert_eq!(
        status.counts.len(),
        1,
        "only the Row home is named: {:?}",
        status.counts
    );
}

#[test]
fn last_settled_advances_on_quiet_rounds_and_past_a_held_file() {
    use crate::model::WallMillis;
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    assert_eq!(
        h.devices[a].engine.status(&h.gov).last_settled,
        None,
        "no round ran yet"
    );
    h.write(a, "research/n.md", scene("s1scene1", "body"), Origin::Kalem);
    h.advance(11_000);
    h.settle();
    assert_eq!(
        h.devices[a].engine.status(&h.gov).last_settled,
        Some(WallMillis::from_unix_ms(h.now)),
        "the upload round settles"
    );
    h.write(a, "research/n.md", scene("s2scene2", "body"), Origin::Other);
    h.advance(11_000);
    h.poll(a);
    h.settle();
    h.advance(61_000);
    h.settle();
    let notices: Vec<_> = h.devices[a]
        .engine
        .status(&h.gov)
        .key_notices
        .iter()
        .map(|n| (n.kind, n.text.clone()))
        .collect();
    assert!(
        notices
            .iter()
            .any(|(kind, _)| *kind == crate::plan::KeyKind::HeldRewrite),
        "the hold stands with its row: {notices:?}"
    );
    assert_eq!(
        h.devices[a].engine.status(&h.gov).last_settled,
        Some(WallMillis::from_unix_ms(h.now)),
        "a held file with its row does not stop the time"
    );
}

#[test]
fn a_plan_settles_only_with_no_waiting_hold() {
    use crate::plan::{Hold, KeyKind, Notice, Plan};
    let key = Harness::new(true).key_of("manuscript/a.md", Some("s1scene1"));
    assert!(
        super::plan_settles(&Plan::empty(Default::default())),
        "an empty plan"
    );
    let mut waiting = Plan::empty(Default::default());
    waiting.hold.push((key.clone(), Hold::Unplaced));
    waiting.notices.push(Notice::new(
        Some(key.clone()),
        KeyKind::PlacedAfterGrace,
        "placed after the grace".to_owned(),
    ));
    assert!(!super::plan_settles(&waiting), "a log-only wait");
    let mut held = Plan::empty(Default::default());
    held.hold.push((key.clone(), Hold::Unparseable));
    held.notices.push(Notice::new(
        Some(key),
        KeyKind::BrokenLocal,
        "a broken edit stays local".to_owned(),
    ));
    assert!(super::plan_settles(&held), "a held file with its row");
}

#[test]
fn book_bytes_sums_live_plaintext_sizes() {
    let first = scene("s1scene1", "body one");
    let second = scene("s2scene2", "body two");
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    h.write(a, "manuscript/a.md", first.clone(), Origin::Kalem);
    h.write(a, "manuscript/b.md", second.clone(), Origin::Kalem);
    h.advance(11_000);
    h.settle();
    assert_eq!(
        h.devices[a].engine.status(&h.gov).book_bytes,
        first.len() as u64 + second.len() as u64,
        "both live scenes count"
    );
    h.delete(a, "manuscript/b.md", Origin::Kalem);
    h.advance(11_000);
    h.settle();
    h.advance(61_000);
    h.settle();
    assert_eq!(
        h.devices[a].engine.status(&h.gov).book_bytes,
        first.len() as u64,
        "the tombstoned scene leaves the sum"
    );
}

#[test]
fn a_restart_keeps_a_mixed_bases_line_ending_forms() {
    let mixed = b"---\nid: s1scene1\n---\none\r\ntwo\n".to_vec();
    let forms = crate::plan::eol_forms_of(&mixed).expect("mixed endings");
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    h.write(a, "research/n.md", mixed.clone(), Origin::Kalem);
    h.advance(11_000);
    h.settle();
    let saved = crate::state::SyncState::parse(&h.saved[a].0).expect("the saved state parses");
    assert_eq!(
        saved.eol_forms.get(&crate::model::B3::of(&mixed)),
        Some(&forms),
        "the persist keeps the base's forms"
    );
    h.crash(a);
    assert_eq!(
        h.devices[a]
            .engine
            .eol_forms_for_test()
            .get(&crate::model::B3::of(&mixed)),
        Some(&forms),
        "the restart seeds them"
    );
}

#[test]
fn a_scan_that_predates_a_hook_leaves_only_status_pending_until_cadence() {
    use crate::engine::{Done, Io};
    use crate::local::LocalOp;
    use crate::sched::{PUSH_IDLE_MS, SCAN_EVERY_MS};

    let mut h = Harness::new(true);
    let a = h.add_device(false);
    let path = "manuscript/a.md";
    let uploaded = scene("s1scene1", "Already uploaded");
    h.write(a, path, uploaded.clone(), Origin::Kalem);
    h.advance(PUSH_IDLE_MS);
    h.settle();
    assert!(!h.devices[a].engine.status(&h.gov).local_pending);

    h.advance(SCAN_EVERY_MS);
    let scan_started = h.at().as_u64();
    let Step::Io(Io::Local(scan @ LocalOp::Scan { .. })) = h.poll_step(a) else {
        panic!("the scheduled scan starts");
    };
    let reply = h.devices[a].local.exec(&scan);
    h.write(a, path, uploaded, Origin::Kalem);
    h.advance(PUSH_IDLE_MS);
    let now = h.at();
    h.devices[a].engine.finish(now, Done::Local(reply));
    let before = h.counts[a];
    let next_scan = crate::model::Millis::from_u64(scan_started + SCAN_EVERY_MS);
    assert!(matches!(h.drive(a), Step::Wait(Some(at)) if at == next_scan));
    assert!(h.devices[a].engine.sched.due_at(path).is_none());
    assert!(
        !h.devices[a].engine.local_pending(),
        "status alone cannot wake the worker on network recovery"
    );
    assert!(
        h.devices[a].engine.status(&h.gov).local_pending,
        "the scan predates the save"
    );
    assert_eq!(h.counts[a], before, "settlement adds no work");

    h.advance(SCAN_EVERY_MS - PUSH_IDLE_MS - 1);
    assert!(matches!(h.drive(a), Step::Wait(Some(at)) if at == next_scan));
    assert!(h.devices[a].engine.status(&h.gov).local_pending);
    assert_eq!(h.counts[a], before);

    h.advance(1);
    h.settle();
    assert!(
        !h.devices[a].engine.status(&h.gov).local_pending,
        "cadence covers the save"
    );
    assert_eq!(
        h.counts[a],
        OpCounts {
            scans: before.scans + 1,
            ..before
        },
        "the same cadence scan runs without a network request"
    );
}

#[test]
fn an_incomplete_scan_cannot_settle_an_absent_hook_path() {
    use crate::engine::{Done, Io};
    use crate::local::{LocalOp, LocalReply};
    use crate::sched::{PUSH_IDLE_MS, SCAN_EVERY_MS};

    let mut h = Harness::new(true);
    let a = h.add_device(false);
    h.settle();
    let path = "manuscript/a.md";
    h.write(a, path, scene("s1scene1", "Never uploaded"), Origin::Kalem);
    h.delete(a, path, Origin::Kalem);
    h.advance(PUSH_IDLE_MS);
    let Step::Io(Io::Local(scan @ LocalOp::Scan { .. })) = h.poll_step(a) else {
        panic!("the due starts a scan");
    };
    let Ok(LocalReply::Scanned(mut view)) = h.devices[a].local.exec(&scan) else {
        panic!("a local scan reply");
    };
    assert!(!view.files.contains_key(path));
    view.complete = false;
    let now = h.at();
    h.devices[a]
        .engine
        .finish(now, Done::Local(Ok(LocalReply::Scanned(view))));
    assert!(matches!(h.drive(a), Step::Wait(_)));
    assert!(h.devices[a].engine.sched.due_at(path).is_some());
    assert!(h.devices[a].engine.local_pending());

    h.advance(SCAN_EVERY_MS);
    h.settle();
    assert!(!h.devices[a].engine.local_pending());
    assert!(h.remote_files().is_empty());
}

#[test]
fn an_older_ack_leaves_the_newer_save_pending_across_restart() {
    use crate::engine::Io;
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    let path = "manuscript/a.md";
    h.write(a, path, scene("s1scene1", "Original"), Origin::Kalem);
    h.advance(11_000);
    h.settle();
    assert!(!h.devices[a].engine.status(&h.gov).local_pending);

    h.write(a, path, scene("s1scene1", "Save A"), Origin::Kalem);
    assert!(h.devices[a].engine.status(&h.gov).local_pending);
    h.advance(11_000);
    let upload = loop {
        let step = h.poll_step(a);
        if matches!(step, Step::Io(Io::Remote(RemoteOp::Put { .. }))) {
            break step;
        }
        assert!(h.run_staged(a, step).is_none(), "the upload starts");
    };
    h.write(a, path, scene("s1scene1", "Save B"), Origin::Kalem);
    h.run_staged(a, upload);
    assert!(
        h.devices[a].engine.sched.due_at(path).is_some(),
        "the newer save keeps its debounce deadline"
    );
    assert!(
        h.devices[a].engine.status(&h.gov).local_pending,
        "A confirmed, B is still local"
    );
    assert!(matches!(h.drive(a), Step::Wait(_)));
    h.crash(a);
    assert!(
        h.devices[a].engine.status(&h.gov).local_pending,
        "reconciliation is still pending"
    );
    h.settle();
    h.advance(11_000);
    h.settle();
    assert!(
        !h.devices[a].engine.status(&h.gov).local_pending,
        "{:?}",
        h.devices[a].engine.status(&h.gov)
    );
    assert!(
        h.remote_files()
            .values()
            .any(|bytes| bytes.ends_with(b"Save B\n"))
    );
}

#[test]
fn l34_confirmed_placement_cannot_mask_the_next_writer_move() {
    use crate::local::{LocalEntry, LocalView};
    use crate::model::{B3, Ident, IdentOf, Millis, Stamp, Version};
    use crate::plan::{Push, PushReason, RemoteObject, RemoteView};
    use crate::remote::Cond;
    use crate::state::Applying;
    use std::collections::BTreeMap;

    let source = "manuscript/ch1/a.md";
    let destination = "manuscript/ch1/a-2.md";
    let sent_path = "manuscript/CH1/a-2.md";
    let ident = Ident::parse("s1scene1").expect("an id");
    let bytes = scene("s1scene1", "edited");
    let hash = B3::of(&bytes);
    let mut failures = Vec::new();
    for reason in [PushReason::Edit, PushReason::Clash] {
        for via_412 in [false, true] {
            let mut engine = bare_engine();
            engine.first_done = true;
            let key = engine.keys.key_of(source, &IdentOf::Id(ident.clone()));
            let v1 = Version::new("1".to_owned());
            let v2 = Version::new("2".to_owned());
            let stamp = |counter| Stamp {
                counter,
                device: device("devaaaaa"),
            };
            engine.state.applying.insert(
                key.clone(),
                Applying {
                    version: v1.clone(),
                    stamp: stamp(1),
                    states: [source, destination]
                        .map(|path| (path.to_owned(), Some(hash)))
                        .to_vec(),
                    place: true,
                },
            );
            engine.local_view = Some(LocalView {
                files: BTreeMap::from([(
                    destination.to_owned(),
                    LocalEntry {
                        size: bytes.len() as u64,
                        blake3: Some(hash),
                        ident: IdentOf::Id(ident.clone()),
                    },
                )]),
                stashes: BTreeMap::new(),
                project_id: None,
                complete: true,
                case_insensitive: true,
                adopted: Vec::new(),
            });
            let sending = super::Sending {
                epoch: None,
                observed_change: 0,
                push: Push {
                    key: key.clone(),
                    reason,
                    cond: Cond::IfMatch(v1),
                    path: sent_path.to_owned(),
                    blake3: Some(hash),
                    size: Some(bytes.len() as u64),
                    ident: Some(ident.clone()),
                    base: Some(stamp(1)),
                },
                local_path: destination.to_owned(),
                bytes: bytes.clone(),
                read: true,
                sent_path: sent_path.to_owned(),
                blob_bid: None,
                blob_done: true,
                sealed: None,
                sealed_is_blob: false,
                stamp: Some(stamp(2)),
                commit_emitted: false,
                after_412: None,
                upload: None,
            };
            if via_412 {
                engine.confirm_sending_412(Millis::from_u64(0), &sending, &v2);
            } else {
                engine.confirm_sending(Millis::from_u64(0), &sending, &v2);
            }
            let retired = !engine.state.applying.contains_key(&key);
            let local = engine.local_view.as_mut().expect("the view");
            let file = local.files.remove(destination).expect("the placed file");
            local.files.insert(source.to_owned(), file);
            engine.local_bytes.insert(source.to_owned(), bytes.clone());
            engine.local_ready = true;
            engine.view_ready = true;
            engine.remote_view = RemoteView {
                objects: BTreeMap::from([(key.clone(), RemoteObject::Same { version: v2 })]),
                complete: true,
            };
            engine.maybe_plan(Millis::from_u64(1));
            let queued = engine.queue.iter().any(|push| {
                push.key == key
                    && push.reason == PushReason::Edit
                    && crate::plan::same_path(source, &push.path, true)
            });
            if !retired || !queued {
                failures.push((reason, via_412, retired, queued));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "reason, via 412, retired, queued move: {failures:?}"
    );
}

#[test]
fn l35_copy_only_clash_preserves_the_other_edit_across_the_pre_apply_persist() {
    l35_copy_only_clash(false, None);
}

#[test]
fn l35_a_failed_copy_suppresses_its_adopt_and_queued_clash() {
    l35_copy_only_clash(true, None);
}

#[test]
fn l35_a_checkpoint_failure_does_not_lose_the_other_writers_edit() {
    l35_copy_only_clash(false, Some(false));
}

#[test]
fn l35_checkpoint_failure_control_preserves_the_edit_with_its_push_withdrawn() {
    l35_copy_only_clash(false, Some(true));
}

fn l35_copy_only_clash(test_failed_copy: bool, test_checkpoint_failure: Option<bool>) {
    use crate::engine::{Done, Io};
    use crate::local::{CopyOrigin, LocalEntry, LocalOp, LocalReply, LocalView};
    use crate::meta::FileMeta;
    use crate::model::{B3, Ident, IdentOf, Millis, Stamp, Version};
    use crate::plan::{self, PlanCtx, PushReason, RemoteObject, RemoteView};
    use crate::state::{Applying, Base, Entry, SyncState};
    use std::collections::BTreeMap;

    let mut engine = bare_engine();
    engine.first_done = true;
    let entry_path = "manuscript/a.md";
    let placed_path = "manuscript/a-2.md";
    let ident = Ident::parse("s1scene1").unwrap();
    let ours = scene(ident.as_str(), "local writer edit");
    let theirs = scene(ident.as_str(), "other writer edit");
    let base = scene(ident.as_str(), "common base");
    let incoming = b"unrelated incoming file";
    let key = engine.keys.key_of(entry_path, &IdentOf::Id(ident.clone()));
    let incoming_key = engine.keys.key_of(entry_path, &IdentOf::NoId);
    let stamp = |counter| Stamp {
        counter,
        device: device("devbbbbb"),
    };
    let v1 = Version::new("1".to_owned());
    let v2 = Version::new("2".to_owned());
    engine.state.entries.insert(
        key.clone(),
        Entry {
            path: entry_path.to_owned(),
            version: v1.clone(),
            stamp: stamp(1),
            base: Base::Live {
                blake3: B3::of(&base),
                size: base.len() as u64,
            },
            ident: Some(ident.clone()),
            sealed_size: None,
        },
    );
    engine.state.applying.insert(
        key.clone(),
        Applying {
            version: v1.clone(),
            stamp: stamp(1),
            states: [entry_path, placed_path]
                .map(|path| (path.to_owned(), Some(B3::of(&ours))))
                .to_vec(),
            place: true,
        },
    );
    let local = LocalView {
        files: BTreeMap::from([(
            placed_path.to_owned(),
            LocalEntry {
                size: ours.len() as u64,
                blake3: Some(B3::of(&ours)),
                ident: IdentOf::Id(ident.clone()),
            },
        )]),
        stashes: BTreeMap::new(),
        project_id: None,
        complete: true,
        case_insensitive: false,
        adopted: Vec::new(),
    };
    let local_bytes = BTreeMap::from([(placed_path.to_owned(), ours.clone())]);
    let remote = RemoteView {
        objects: BTreeMap::from([
            (
                key.clone(),
                RemoteObject::File {
                    version: v2.clone(),
                    meta: FileMeta {
                        path: placed_path.to_owned(),
                        stamp: stamp(2),
                        base: Some(stamp(1)),
                        size: theirs.len() as u64,
                        blake3: B3::of(&theirs),
                        deflate: false,
                        blob: None,
                        ident: Some(ident),
                        rule: 1,
                    },
                    content: theirs.clone(),
                },
            ),
            (
                incoming_key.clone(),
                RemoteObject::File {
                    version: Version::new("9".to_owned()),
                    meta: FileMeta {
                        path: entry_path.to_owned(),
                        stamp: stamp(9),
                        base: None,
                        size: incoming.len() as u64,
                        blake3: B3::of(incoming),
                        deflate: false,
                        blob: None,
                        ident: None,
                        rule: 1,
                    },
                    content: incoming.to_vec(),
                },
            ),
        ]),
        complete: true,
    };
    let ctx = PlanCtx::default();
    let plan = plan::plan(
        &engine.state,
        &local,
        &remote,
        &engine.keys,
        &engine.cfg,
        &ctx,
        &local_bytes,
    );
    assert!(
        matches!(plan.apply.ops.as_slice(), [
        ApplyOp::Copy { original, bytes, origin: CopyOrigin::OtherClash, .. },
        ApplyOp::Write { path, expect: Expect::Absent, .. },
    ] if original == placed_path && bytes.bytes() == theirs && path == entry_path),
        "ops: {:?}, holds: {:?}",
        plan.apply.ops,
        plan.hold
    );
    assert!(
        plan.adopt
            .iter()
            .any(|(k, entry)| k == &key && entry.version == v2)
    );
    assert!(
        plan.push
            .iter()
            .any(|push| push.key == key && push.reason == PushReason::Clash)
    );

    if let Some(withdraw_push) = test_checkpoint_failure {
        use crate::local::{LocalError, ReadFile};
        use crate::remote::{Body, Cond, Reply};
        use crate::sim::{MemLocal, MemLocalConfig};

        let now = Millis::from_u64(0);
        let gov = crate::gov::Governor::new();
        let RemoteObject::File { meta, .. } = &remote.objects[&key] else {
            unreachable!()
        };
        let mut vault = MemRemote::hosted();
        for (version, body, cond) in [
            (v1.clone(), base.as_slice(), Cond::IfNoneMatchAny),
            (v2.clone(), theirs.as_slice(), Cond::IfMatch(v1.clone())),
        ] {
            let mut file = meta.clone();
            file.size = body.len() as u64;
            file.blake3 = B3::of(body);
            if version == v1 {
                file.stamp = stamp(1);
                file.base = None;
            }
            let sealed = crate::vault::seal_file(&engine.keys, &key, &file, body).unwrap();
            assert!(
                matches!(vault.exec(&RemoteOp::Put { key: key.clone(), body: sealed, cond, epoch: None }),
                Ok(Reply::Stored { version: Some(got), .. }) if got == version)
            );
        }
        let new_disk = |history| {
            MemLocal::new(MemLocalConfig {
                seed: 17,
                case_insensitive: false,
                history,
                project_id: None,
            })
        };
        let mut disk = new_disk(true);
        disk.write(now, placed_path, ours.clone(), Origin::Kalem);
        let mut writer_disk = new_disk(false);
        writer_disk.write(now, placed_path, theirs.clone(), Origin::Kalem);

        engine.state.lamport = meta.stamp.counter.max(stamp(9).counter);
        engine.local_view = Some(local.clone());
        engine.sched.mark_due_now(placed_path);
        engine.post_plan(now, plan, &local);
        assert!(matches!(
            engine.poll_execute(now, &gov),
            Step::Persist { .. }
        ));
        engine.finish(now, crate::engine::Done::Persisted(Ok(())));
        let Step::Io(Io::Local(LocalOp::Apply(batch))) = engine.poll_execute(now, &gov) else {
            panic!("the Apply is next");
        };
        assert!(
            batch.checkpoint,
            "the adapter takes a checkpoint before its Copy"
        );
        engine.sched.scan_started(now);
        assert!(!engine.sched.note_stale(placed_path));
        engine.finish(now, Done::Local(Err(LocalError::CheckpointFailed)));
        if !withdraw_push {
            assert!(!engine.sched.scan_due(now));
            assert!(!engine.push_path_actionable(now, placed_path));
        }
        if withdraw_push {
            engine.queue.retain(|push| push.key != key);
        }
        assert!(disk.list_prefix(".kalem/conflicts/").is_empty());

        for _ in 0..20 {
            match engine.poll_execute(now, &gov) {
                Step::Persist { .. } => engine.finish(now, crate::engine::Done::Persisted(Ok(()))),
                Step::Io(Io::Local(LocalOp::Read(paths))) => {
                    assert_eq!(paths, [placed_path]);
                    engine.finish(
                        now,
                        crate::engine::Done::Local(Ok(LocalReply::Read(vec![ReadFile {
                            path: placed_path.to_owned(),
                            bytes: Some(Body::inline(disk.get(placed_path).unwrap().to_vec())),
                        }]))),
                    );
                }
                Step::Io(Io::Remote(op @ RemoteOp::Put { .. })) => {
                    let answer = vault.exec(&op);
                    assert!(matches!(
                        answer,
                        Ok(Reply::Stored {
                            version: Some(_),
                            ..
                        })
                    ));
                    engine.finish(now, crate::engine::Done::Remote(answer));
                }
                Step::Wait(_) => break,
                other => panic!("unexpected step: {other:?}"),
            }
        }

        let landed = vault.write_log().last().unwrap();

        if landed.version != v2 {
            let crate::vault::Opened::File(file) =
                crate::vault::open(&engine.keys, &key, &landed.bytes).unwrap()
            else {
                panic!("the failed round pushed a live file");
            };
            assert_eq!(file.content.as_slice(), ours);
            assert_eq!(file.meta.base.as_ref(), Some(&meta.stamp));

            let mut writer = fresh_state("devbbbbb");
            writer.entries.insert(
                key.clone(),
                Entry {
                    path: placed_path.to_owned(),
                    version: v2.clone(),
                    stamp: meta.stamp.clone(),
                    base: Base::Live {
                        blake3: meta.blake3,
                        size: meta.size,
                    },
                    ident: meta.ident.clone(),
                    sealed_size: None,
                },
            );
            let writer_view = match writer_disk
                .exec(&LocalOp::Scan {
                    scope: crate::local::Scope::All,
                    opaque: Default::default(),
                })
                .unwrap()
            {
                LocalReply::Scanned(view) => view,
                other => panic!("the writer scans: {other:?}"),
            };
            let received = RemoteView {
                complete: true,
                objects: BTreeMap::from([(
                    key.clone(),
                    RemoteObject::File {
                        version: landed.version.clone(),
                        meta: file.meta,
                        content: file.content.to_vec(),
                    },
                )]),
            };
            let apply = plan::plan(
                &writer,
                &writer_view,
                &received,
                &engine.keys,
                &engine.cfg,
                &ctx,
                &BTreeMap::from([(placed_path.to_owned(), theirs.clone())]),
            );
            assert!(matches!(
                apply.apply.ops.as_slice(),
                [ApplyOp::Write { .. }]
            ));
            let mut batch = apply.apply;
            batch.checkpoint = false;
            assert!(matches!(writer_disk.exec(&LocalOp::Apply(batch)),
                Ok(LocalReply::Applied(outcomes)) if outcomes.iter().all(|outcome| matches!(outcome, crate::local::Outcome::Done(_)))));
            assert_eq!(writer_disk.get(placed_path), Some(ours.as_slice()));
        }

        let available = [disk, writer_disk].iter().any(|disk| {
            disk.list_prefix("")
                .iter()
                .any(|path| disk.get(path) == Some(theirs.as_slice()))
        });

        assert!(
            available,
            "the checkpoint failed and the edit has no live or conflict copy"
        );
        assert_eq!(engine.state.entries[&key].version, v1);
        assert_eq!(engine.state.pending[&key].version, v2);
        let retry = plan::plan(
            &engine.state,
            &local,
            &remote,
            &engine.keys,
            &engine.cfg,
            &ctx,
            &local_bytes,
        );
        assert!(
            retry
                .apply
                .ops
                .iter()
                .any(|op| matches!(op, ApplyOp::Copy { bytes, .. } if bytes.bytes() == theirs))
        );
        assert!(
            retry
                .push
                .iter()
                .any(|push| push.key == key && push.reason == PushReason::Clash)
        );
        return;
    }

    if test_failed_copy {
        use crate::local::{LocalFail, Outcome, ReadFile};
        let initial = engine.state.clone();
        let mut after = Vec::new();
        for outcomes in [
            vec![
                Outcome::Failed(LocalFail::Locked),
                Outcome::Done(Some(B3::of(incoming))),
            ],
            vec![Outcome::Stale(None), Outcome::Done(Some(B3::of(incoming)))],
            vec![
                Outcome::Failed(LocalFail::Locked),
                Outcome::Failed(LocalFail::Locked),
            ],
            vec![Outcome::Stale(None), Outcome::Stale(None)],
            Vec::new(),
        ] {
            let mut engine = bare_engine();
            engine.first_done = true;
            let mut round = plan.clone();
            round.applying.retain(|(k, _)| k == &incoming_key);
            let delayed = round
                .adopt
                .iter()
                .find(|(k, _)| k == &key)
                .cloned()
                .unwrap();
            round.adopt.retain(|(k, _)| k != &key);
            let now = Millis::from_u64(0);
            let gov = crate::gov::Governor::default();
            engine.state = initial.clone();
            engine.local_view = Some(local.clone());
            engine.sched.mark_due_now(placed_path);
            engine.post_plan(now, round, &local);
            engine.plan.as_mut().unwrap().adopt.push(delayed);
            assert!(matches!(
                engine.poll_execute(now, &gov),
                Step::Persist { .. }
            ));
            engine.finish(now, crate::engine::Done::Persisted(Ok(())));
            assert!(matches!(
                engine.poll_execute(now, &gov),
                Step::Io(crate::engine::Io::Local(LocalOp::Apply(_)))
            ));
            let incoming_landed = matches!(outcomes.get(1), Some(Outcome::Done(_)));
            engine.finish(now, Done::Local(Ok(LocalReply::Applied(outcomes))));
            let Step::Persist { state, .. } = engine.poll_execute(now, &gov) else {
                panic!("expected the post-Apply persist");
            };
            let saved = SyncState::parse(&state).unwrap();
            assert_eq!(saved.entries.contains_key(&incoming_key), incoming_landed);
            let adopted = saved.entries[&key].version == v2;
            let pending = saved.pending.contains_key(&key);
            let push = engine
                .queue
                .iter()
                .any(|push| push.key == key && push.reason == PushReason::Clash);
            engine.finish(now, crate::engine::Done::Persisted(Ok(())));
            let mut put = false;
            for _ in 0..8 {
                match engine.poll_execute(now, &gov) {
                    Step::Persist { .. } => {
                        engine.finish(now, crate::engine::Done::Persisted(Ok(())))
                    }
                    Step::Io(crate::engine::Io::Local(LocalOp::Read(paths))) => {
                        assert_eq!(paths, [placed_path]);
                        engine.finish(
                            now,
                            crate::engine::Done::Local(Ok(LocalReply::Read(vec![ReadFile {
                                path: placed_path.to_owned(),
                                bytes: Some(crate::remote::Body::inline(ours.clone())),
                            }]))),
                        );
                    }
                    Step::Io(crate::engine::Io::Remote(crate::remote::RemoteOp::Put {
                        key: sent,
                        cond,
                        ..
                    })) => {
                        assert_eq!(sent, key);
                        assert_eq!(cond, crate::remote::Cond::IfMatch(v2.clone()));
                        put = true;
                        break;
                    }
                    _ => break,
                }
            }
            after.push((adopted, pending, push, put));
        }
        assert_eq!(after, [(false, true, false, false); 5]);
        return;
    }

    assert!(!plan.applying.iter().any(|(k, _)| k == &key));
    assert!(plan.applying.iter().any(|(k, _)| k == &incoming_key));
    assert!(plan.linked.contains(&key));
    let now = Millis::from_u64(0);
    let gov = crate::gov::Governor::default();
    engine.post_plan(now, plan, &local);
    let Step::Persist { state, .. } = engine.poll_execute(now, &gov) else {
        panic!("the unrelated write needs a pre-Apply persist");
    };
    let saved = SyncState::parse(&state).unwrap();
    assert_eq!(saved.pending[&key].version, v2);
    assert_eq!(saved.entries[&key].version, v1);
    let recovered = plan::plan(
        &saved,
        &local,
        &remote,
        &engine.keys,
        &engine.cfg,
        &ctx,
        &local_bytes,
    );
    let push = recovered.push.iter().find(|push| push.key == key).unwrap();
    assert_eq!(push.blake3, Some(B3::of(&ours)));
    assert_eq!(push.cond, crate::remote::Cond::IfMatch(v2));
    assert_eq!(push.reason, crate::plan::PushReason::Clash);
    assert!(
        recovered
            .apply
            .ops
            .iter()
            .any(|op| { matches!(op, ApplyOp::Copy { bytes, .. } if bytes.bytes() == theirs) })
    );

    let mut single_remote = remote;
    single_remote.objects.remove(&incoming_key);
    let mut single = bare_engine();
    single.first_done = true;
    single.state = saved;
    single.state.pending.remove(&incoming_key);
    single.state.applying.remove(&incoming_key);
    let round = plan::plan(
        &single.state,
        &local,
        &single_remote,
        &single.keys,
        &single.cfg,
        &ctx,
        &local_bytes,
    );
    assert!(round.applying.is_empty());
    single.post_plan(now, round, &local);
    assert_eq!(single.state.entries[&key].version, v1);
    assert!(matches!(
        single.poll_execute(now, &gov),
        Step::Io(Io::Local(LocalOp::Apply(batch))) if matches!(batch.ops.as_slice(), [ApplyOp::Copy { .. }])
    ));
    single.finish(
        now,
        Done::Local(Ok(LocalReply::Applied(vec![crate::local::Outcome::Done(
            Some(B3::of(&theirs)),
        )]))),
    );
    assert_eq!(single.state.entries[&key].version.as_str(), "2");
    assert!(!single.state.pending.contains_key(&key));
}

#[test]
fn l35_confirmations_absorb_the_stamp_and_a_412_delete_releases_quota() {
    use crate::engine::Sending;
    use crate::model::{Millis, Stamp, Version};
    use crate::plan::{Push, PushReason};
    use crate::remote::Cond;

    let path = "manuscript/a.md";
    let v1 = Version::new("1".to_owned());
    let v2 = Version::new("2".to_owned());
    let mut results = Vec::new();
    for via_412 in [false, true] {
        let mut engine = bare_engine();
        let key = engine.keys.key_of(path, &crate::model::IdentOf::NoId);
        let stamp = |counter| Stamp {
            counter,
            device: engine.state.device.clone(),
        };
        let sending = Sending {
            epoch: None,
            push: Push {
                key: key.clone(),
                reason: PushReason::Delete,
                cond: Cond::IfMatch(v1.clone()),
                path: path.to_owned(),
                blake3: None,
                size: None,
                ident: None,
                base: Some(stamp(1)),
            },
            local_path: path.to_owned(),
            observed_change: 0,
            bytes: Vec::new(),
            read: true,
            sent_path: path.to_owned(),
            blob_bid: None,
            blob_done: true,
            sealed: None,
            sealed_is_blob: false,
            stamp: Some(stamp(15)),
            commit_emitted: false,
            after_412: None,
            upload: None,
        };
        engine.quota_held.insert(path.to_owned());
        if via_412 {
            engine.confirm_sending_412(Millis::from_u64(0), &sending, &v2);
        } else {
            engine.confirm_sending(Millis::from_u64(0), &sending, &v2);
        }
        results.push((
            engine.state.lamport,
            engine.take_quota_delete(),
            engine.quota_held.is_empty(),
        ));
        assert_eq!(engine.state.entries[&key].version, v2);
    }
    assert_eq!(results, [(15, true, true), (15, true, true)]);
}

#[test]
fn l35_a_folder_merge_without_a_receipt_rescans_after_apply() {
    use crate::engine::{ExecSub, Io, Stage};
    use crate::local::{LocalOp, Outcome};
    use crate::model::{B3, IdentOf, Millis};
    use crate::plan::types::{OpKeys, OpOwners};
    use crate::remote::Body;

    const PATH: &str = "manuscript/ch1/_folder.yaml";
    let now = Millis::from_u64(0);
    let mut engine = bare_engine();
    let loser = engine.keys.key_of(PATH, &IdentOf::NoId);
    let winner = engine.keys.key_of(
        PATH,
        &IdentOf::Id(crate::model::Ident::parse("folderaa").unwrap()),
    );
    let before = b"id: folderbb\n";
    let after = b"id: folderaa\n";
    let mut plan = crate::plan::Plan::empty(Default::default());
    plan.apply.ops = vec![
        ApplyOp::Copy {
            original: PATH.to_owned(),
            bytes: Body::inline(before.to_vec()),
            secs: 0,
            origin: crate::local::CopyOrigin::LocalPreserved,
        },
        ApplyOp::Write {
            path: PATH.to_owned(),
            bytes: Body::inline(after.to_vec()),
            expect: Expect::Is(B3::of(before)),
        },
    ];
    plan.owners = vec![
        OpOwners::Copy(std::collections::BTreeSet::from([loser.clone()])),
        OpOwners::File(OpKeys {
            planner: loser.clone(),
            owner: winner,
            displaced: Some(loser.clone()),
        }),
    ];
    engine.queue.push_back(crate::plan::Push {
        key: loser,
        reason: crate::plan::PushReason::Merge,
        cond: crate::remote::Cond::IfMatch(crate::model::Version::new("1".to_owned())),
        path: PATH.to_owned(),
        blake3: None,
        size: None,
        ident: None,
        base: None,
    });
    engine.plan = Some(plan);
    engine.stage = Stage::Execute;
    engine.sub = ExecSub::Post;
    engine.state_dirty = false;
    engine.complete_apply(
        now,
        vec![
            Outcome::Done(Some(B3::of(before))),
            Outcome::Done(Some(B3::of(after))),
        ],
    );
    assert!(
        !engine.state_dirty,
        "there is no receipt to clear or adopt to save"
    );
    assert!(matches!(
        engine.poll_execute(now, &crate::gov::Governor::new()),
        Step::Io(Io::Local(LocalOp::Scan { .. }))
    ));
}

#[test]
fn l37_a_folder_merge_crash_keeps_both_files_while_the_tomb_waits() {
    use crate::local::{LocalOp, LocalReply, Outcome};
    use crate::plan::PushReason;

    let (mut h, loser, path) = a_sighted_folder_clash(true);
    let loser_id = if loser == 0 { "folda001" } else { "foldb001" };
    let loser_key = h.key_of(path, Some(loser_id));
    h.advance(61_000);
    h.ping(loser);
    h.advance(1_200);
    let batch = h.apply_prefix_without_finish(loser, 0);
    let plan = h.devices[loser].engine.plan.as_ref().unwrap();
    assert!(plan.applying.iter().all(|(key, _)| key != &loser_key));
    for (key, receipt) in &plan.applying {
        assert!(
            plan.adopt
                .iter()
                .any(|(adopted, entry)| adopted == key && entry.version == receipt.version)
        );
    }
    assert!(
        plan.push
            .iter()
            .any(|push| push.key == loser_key && push.reason == PushReason::Merge)
    );
    assert!(matches!(
        h.devices[loser].local.exec(&LocalOp::Apply(batch)),
        Ok(LocalReply::Applied(outcomes)) if outcomes.iter().all(|op| matches!(op, Outcome::Done(_)))
    ));
    h.crash(loser);
    for _ in 0..3 {
        h.advance(61_000);
        h.ping_all();
        h.advance(1_200);
        h.settle();
    }
    let stored = h.remote.exec(&RemoteOp::Get {
        key: loser_key.clone(),
    });
    let Ok(crate::remote::Reply::Object { body, .. }) = stored else {
        panic!("the loser's key is stored");
    };
    assert!(matches!(
        crate::vault::open(&h.keys, &loser_key, body.bytes()),
        Ok(crate::vault::Opened::File(_))
    ));
    assert!(
        h.devices[loser]
            .engine
            .key_notices
            .iter()
            .any(|notice| notice.key.as_ref() == Some(&loser_key)
                && notice.kind == crate::plan::KeyKind::MergeWaitsBytes)
    );
    assert!(
        h.conflict_copies(loser)
            .contains(&format!("id: {loser_id}\n").into_bytes())
    );
    let winner_id = if loser == 0 { "foldb001" } else { "folda001" };
    assert_eq!(
        h.local_files(loser).get(path),
        Some(&format!("id: {winner_id}\n").into_bytes())
    );
}

#[test]
fn l35_a_resend_row_confirms_placement_and_finishes_staged_upload() {
    l35_a_resend_confirms_placement_and_finishes_staged_upload(true);
}

#[test]
fn l35_a_stored_resend_absorbs_its_stamp() {
    l35_a_resend_confirms_placement_and_finishes_staged_upload(false);
}

#[test]
fn l35_an_unconfirmed_placement_survives_an_own_write_adopt() {
    use crate::model::{B3, IdentOf, Millis, Stamp, Version};
    use crate::state::{Applying, Base, Entry};

    let from = "manuscript/a.md";
    let to = "manuscript/a-2.md";
    let mut engine = bare_engine();
    let key = engine.keys.key_of(from, &IdentOf::NoId);
    let placement = Applying {
        version: Version::new("1".to_owned()),
        stamp: Stamp {
            counter: 1,
            device: engine.state.device.clone(),
        },
        states: [from, to]
            .map(|path| (path.to_owned(), Some(B3::of(b"placed bytes"))))
            .into(),
        place: true,
    };
    for linked in [false, true] {
        engine.state.applying.insert(key.clone(), placement.clone());
        let mut plan = crate::plan::Plan::empty(Default::default());
        plan.adopt.push((
            key.clone(),
            Entry {
                path: to.to_owned(),
                version: Version::new("2".to_owned()),
                stamp: Stamp {
                    counter: 2,
                    device: engine.state.device.clone(),
                },
                base: Base::Live {
                    blake3: B3::of(b"earlier upload"),
                    size: b"earlier upload".len() as u64,
                },
                ident: None,
                sealed_size: None,
            },
        ));
        let now = Millis::from_u64(0);
        if linked {
            plan.linked.insert(key.clone());
            plan.apply.ops.push(ApplyOp::Copy {
                original: to.to_owned(),
                bytes: crate::remote::Body::inline(b"earlier upload".to_vec()),
                secs: 0,
                origin: crate::local::CopyOrigin::OtherPreserved,
            });
            plan.owners.push(crate::plan::types::OpOwners::Copy(
                std::collections::BTreeSet::from([key.clone()]),
            ));
            engine.plan = Some(plan);
            engine.complete_apply(now, vec![crate::local::Outcome::Done(None)]);
        } else {
            engine.post_plan(
                now,
                plan,
                &crate::local::LocalView {
                    files: Default::default(),
                    stashes: Default::default(),
                    project_id: None,
                    complete: true,
                    case_insensitive: false,
                    adopted: Vec::new(),
                },
            );
        }
        assert_eq!(engine.state.entries[&key].version.as_str(), "2");
        assert_eq!(engine.state.applying[&key], placement);
    }
}

fn l35_a_resend_confirms_placement_and_finishes_staged_upload(via_list: bool) {
    use crate::engine::{Done, FetchMode, FetchState, Outstanding, ResendState, RowVer};
    use crate::model::{B3, Stamp, Version};
    use crate::plan::{FirstSyncAnswer, Push, PushReason};
    use crate::remote::{Cond, Reply};
    use crate::state::{Applying, FirstSyncDecision, FirstSyncRow};
    use std::collections::{BTreeMap, BTreeSet};

    let mut engine = bare_engine();
    let path = "manuscript/place-2.md";
    let key = engine.keys.key_of(path, &crate::model::IdentOf::NoId);
    let replaced = engine
        .keys
        .key_of("manuscript/other.md", &crate::model::IdentOf::NoId);
    let body = b"opaque working bytes";
    let hash = B3::of(body);
    let stamp = |counter| Stamp {
        counter,
        device: engine.state.device.clone(),
    };
    let v1 = Version::new("1".to_owned());
    let v2 = Version::new("2".to_owned());
    let sealed = crate::vault::seal_file(
        &engine.keys,
        &key,
        &crate::meta::FileMeta {
            path: path.to_owned(),
            stamp: stamp(2),
            base: None,
            size: body.len() as u64,
            blake3: hash,
            deflate: false,
            blob: None,
            ident: None,
            rule: crate::meta::RULE,
        },
        body,
    )
    .unwrap();
    let row = FirstSyncRow {
        local_key: key.as_str().to_owned(),
        remote_key: replaced.as_str().to_owned(),
        local_path: path.to_owned(),
        local_hash: Some(hash.to_b64url()),
        remote_path: path.to_owned(),
        remote_version: "9".to_owned(),
        remote_hash: None,
        tomb: false,
    };
    engine.resend = Some(ResendState {
        epoch: None,
        observed_change: 0,
        push: Push {
            key: key.clone(),
            reason: PushReason::Create,
            cond: Cond::IfNoneMatchAny,
            path: path.to_owned(),
            blake3: Some(hash),
            size: Some(body.len() as u64),
            ident: None,
            base: None,
        },
        local_path: row.staging_path(),
        sent_path: path.to_owned(),
        sealed: sealed.clone(),
        stamp: stamp(2),
        blake3: Some(hash),
    });
    engine.state.applying.insert(
        key.clone(),
        Applying {
            version: v1,
            stamp: stamp(1),
            states: vec![
                ("manuscript/place.md".to_owned(), Some(hash)),
                (path.to_owned(), Some(hash)),
            ],
            place: true,
        },
    );
    engine.first_round_progress = false;
    engine.state.first_sync = Some(FirstSyncDecision {
        compared: BTreeSet::from([row]),
        answer: Some(FirstSyncAnswer::UseThis),
        replacements: BTreeMap::new(),
    });
    engine.state.remote_missing.insert(key.clone());
    let mut fetch = FetchState::new(FetchMode::List, true);
    fetch.rows.insert(
        key.clone(),
        RowVer {
            version: v2.clone(),
            hash: Some(*sealed.sha256()),
            parts: 1,
            size: sealed.bytes().len() as u64,
        },
    );
    engine.fetch = Some(fetch);

    if via_list {
        engine.finalise_view(crate::model::Millis::from_u64(0));
    } else {
        engine.outstanding = Some(Outstanding::Put {
            sent: None,
            slot: PutSlot::Resend,
            fenced: true,
        });
        engine.finish(
            crate::model::Millis::from_u64(0),
            Done::Remote(Ok(Reply::Stored {
                receipt: None,
                version: Some(v2.clone()),
            })),
        );
    }
    assert_eq!(engine.state.entries[&key].version, v2);
    assert_eq!(engine.state.lamport, 2);
    assert!(engine.resend.is_none());
    assert!(!engine.state.applying.contains_key(&key));
    assert!(!engine.state.remote_missing.contains(&key));
    assert!(engine.first_round_progress);
    assert!(engine.state.first_sync_cleanup.contains(&(replaced, hash)));
    assert_eq!(transfers(&engine.state, &key), 1);
}
