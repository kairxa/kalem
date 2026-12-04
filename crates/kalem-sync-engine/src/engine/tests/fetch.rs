use super::*;

#[test]
fn batch_b_unknown_l38_cached_fallback_holds_the_unopened_pending() {
    use crate::model::{B3, IdentOf, Stamp, Version};
    use crate::plan::RemoteObject;
    use crate::state::{Base, Entry, Pending};

    let mut engine = bare_engine();
    let path = "research/note.txt";
    let key = engine.keys.key_of(path, &IdentOf::NoId);
    let entry_version = Version::new("1".to_owned());
    let pending_version = Version::new("2".to_owned());
    engine.state.entries.insert(
        key.clone(),
        Entry {
            path: path.to_owned(),
            version: entry_version.clone(),
            stamp: Stamp {
                counter: 1,
                device: engine.state.device.clone(),
            },
            base: Base::Live {
                blake3: B3::of(b"prior bytes"),
                size: 11,
            },
            ident: None,
            sealed_size: None,
        },
    );
    engine.state.pending.insert(
        key.clone(),
        Pending {
            version: pending_version.clone(),
            hold: None,
        },
    );
    engine.build_cached_view();
    assert!(matches!(
        &engine.remote_view.objects[&key],
        RemoteObject::Unknown { expected } if expected == &pending_version
    ));
    assert_eq!(engine.state.pending[&key].version, pending_version);

    engine.state.pending.get_mut(&key).unwrap().version = Version::new(String::new());
    engine.build_cached_view();
    assert!(matches!(
        &engine.remote_view.objects[&key],
        RemoteObject::Same { version } if version == &entry_version
    ));

    engine.state.pending.get_mut(&key).unwrap().version = pending_version;
    engine.missing_confirmed.insert(key.clone());
    engine.build_cached_view();
    assert!(!engine.remote_view.objects.contains_key(&key));
}

#[test]
fn refuses_a_storage_that_ignores_conditions() {
    let keys = vault_keys();
    let bind = Binding {
        remote_project_id: Some("p1".to_owned()),
        first_sync: false,
    };
    let mut caps = MemRemote::hosted().caps();
    caps.conditions = crate::remote::Conditions::Ignored;
    let refused = Engine::new(
        fresh_state("daaaaaaa"),
        0,
        keys,
        bind,
        caps,
        config("1.0.0"),
    );
    assert!(
        matches!(refused, Err(Refused::ConditionsIgnored)),
        "refused"
    );
}

#[test]
fn an_edit_syncs_up_and_down() {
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
    let remote = h.remote_files();
    assert_eq!(remote.len(), 1, "one file lands, got {}", remote.len());
    assert_eq!(
        remote.get("manuscript/a.md").expect("the scene"),
        &scene("s1scene1", "body")
    );
    h.ping_all();
    h.advance(1_200);
    h.settle();
    let local = h.local_files(b);
    assert_eq!(
        local.get("manuscript/a.md").expect("the scene"),
        &scene("s1scene1", "body"),
        "the joiner downloads it"
    );
    assert!(h.saved_state(a).pause.is_none(), "a rests unpaused");
    assert!(h.saved_state(b).pause.is_none(), "b rests unpaused");
}

#[test]
fn an_edit_waits_for_its_due() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body"),
        Origin::Kalem,
    );
    h.settle();
    let puts = h.counts[a].puts;
    assert!(puts >= 1, "the first scene uploads, got {puts}");
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body plus"),
        Origin::Kalem,
    );
    h.drive(a);
    assert_eq!(h.counts[a].puts, puts, "no push before the due");
    h.advance(10_000);
    h.drive(a);
    assert_eq!(h.counts[a].puts, puts + 1, "one push at the due");
    h.settle();
    let remote = h.remote_files();
    assert_eq!(
        remote.get("manuscript/a.md").expect("the scene"),
        &scene("s1scene1", "body plus")
    );
}

#[test]
fn steady_edits_push_by_30s() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    h.write(a, "manuscript/a.md", scene("s1scene1", "v0"), Origin::Kalem);
    h.settle();
    let puts = h.counts[a].puts;
    for n in 1..=5 {
        h.advance(9_000);
        h.write(
            a,
            "manuscript/a.md",
            scene("s1scene1", &format!("v{n}")),
            Origin::Kalem,
        );
        h.drive(a);
        if n <= 4 {
            assert_eq!(h.counts[a].puts, puts, "no push before the due (drive {n})");
        }
    }
    assert_eq!(
        h.counts[a].puts,
        puts + 1,
        "steady edits push once by 30 s, got {}",
        h.counts[a].puts - puts
    );
}

#[test]
fn hint_fetch_waits_for_its_delay() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    h.write(a, "manuscript/a.md", scene("s1scene1", "v0"), Origin::Kalem);
    h.settle();
    let b = h.add_device(true);
    h.ping(b);
    h.advance(1_200);
    h.settle();
    h.advance(10_000);
    h.settle();
    h.drive(b);
    h.write(a, "manuscript/a.md", scene("s1scene1", "v1"), Origin::Kalem);
    h.advance(10_000);
    h.settle();
    assert_eq!(
        h.remote_files().get("manuscript/a.md").expect("the scene"),
        &scene("s1scene1", "v1"),
        "the second version lands"
    );
    h.ping(b);
    let lists = h.counts[b].lists;
    h.drive(b);
    assert_eq!(h.counts[b].lists, lists, "no fetch before the delay");
    h.advance(1_200);
    h.drive(b);
    assert_eq!(h.counts[b].lists, lists + 1, "one fetch at the delay");
    h.settle();
    assert_eq!(
        h.local_files(b).get("manuscript/a.md").expect("the scene"),
        &scene("s1scene1", "v1"),
        "the file downloads after the delay"
    );
}

#[test]
fn a_scene_switch_sends_now() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body"),
        Origin::Kalem,
    );
    h.settle();
    let puts = h.counts[a].puts;
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body plus"),
        Origin::Kalem,
    );
    h.hint(a, Hint::SceneSwitch("manuscript/a.md".to_owned()));
    h.drive(a);
    assert_eq!(h.counts[a].puts, puts + 1, "the switch sends now");
}

#[test]
fn an_app_update_releases_parks_and_repasses_reads() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body"),
        Origin::Kalem,
    );
    h.settle();
    let b = h.add_device(true);
    h.ping(b);
    h.advance(1_200);
    let key = h.key_of("manuscript/a.md", Some("s1scene1"));
    h.remote.refuse_key(&key, 500, None);
    h.drive(b);
    assert!(!h.saved_state(b).parked.is_empty(), "the read parks");
    assert!(
        !h.local_files(b).contains_key("manuscript/a.md"),
        "nothing applied while parked"
    );
    let gets = h.counts[b].gets;
    assert_eq!(gets, 1, "the refused GET went out");
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body plus"),
        Origin::Kalem,
    );
    h.advance(31_000);
    h.remote.clear_key_refusal(&key);
    h.drive(a);
    assert_eq!(
        h.remote_files().get("manuscript/a.md").expect("the scene"),
        &scene("s1scene1", "body plus"),
        "the second version lands"
    );
    h.ping(b);
    h.advance(1_200);
    h.drive(b);
    assert_eq!(h.counts[b].gets, gets, "no GET while parked");
    h.app_updated(b, "1.0.1");
    h.settle();
    assert!(
        h.saved_state(b).parked.is_empty(),
        "the update releases the park"
    );
    assert_eq!(h.counts[b].gets, gets + 1, "the update re-reads");
    assert_eq!(
        h.local_files(b).get("manuscript/a.md").expect("the scene"),
        &scene("s1scene1", "body plus"),
        "the file downloads after the update"
    );
}

#[test]
fn a_refused_listing_pauses_reads_until_an_update() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body"),
        Origin::Kalem,
    );
    h.remote.refuse_changes(500);
    h.drive(a);
    assert!(
        matches!(h.saved_state(a).pause, Some(Pause::NoResend { .. })),
        "reads pause"
    );
    h.remote.clear_changes_refusal();
    h.settle();
    assert_eq!(h.remote_files().len(), 1, "the push goes on");
    assert!(
        matches!(h.saved_state(a).pause, Some(Pause::NoResend { .. })),
        "still paused without an update"
    );
    h.app_updated(a, "1.0.1");
    h.drive(a);
    assert!(h.saved_state(a).pause.is_none(), "the update lifts it");
}

#[test]
fn an_incremental_fetch_treats_silent_entries_as_same() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body"),
        Origin::Kalem,
    );
    h.settle();
    let b = h.add_device(true);
    h.ping(b);
    h.advance(1_200);
    h.settle();
    assert_eq!(h.local_files(b).len(), 1, "the joiner downloads");
    h.ping(b);
    h.advance(61_000);
    h.settle();
    assert_eq!(h.counts[b].puts, 0, "silence uploads nothing");
    assert_eq!(h.saved_state(b).entries.len(), 1, "the entry stands");
    h.ping(b);
    h.advance(61_000);
    h.settle();
    assert_eq!(h.counts[b].puts, 0, "still nothing past 60 s");
    assert_eq!(h.saved_state(b).entries.len(), 1, "the entry still stands");
}

#[test]
fn a_412_found_newer_version_is_read_again_after_an_update() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    h.write(a, "manuscript/a.md", scene("s1scene1", "v1"), Origin::Kalem);
    h.advance(11_000);
    h.settle();
    let key = h.key_of("manuscript/a.md", Some("s1scene1"));
    let ident = crate::model::Ident::parse("s1scene1");
    h.plant_rule2(&key, "manuscript/a.md", ident, scene("s1scene1", "v2"));
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "v1b"),
        Origin::Kalem,
    );
    h.advance(11_000);
    h.settle();
    let saved = h.saved_state(a);
    let hold = &saved.pending.get(&key).expect("pending").hold;
    assert!(
        matches!(hold, Some(PendingHold::NeedsUpdate { app }) if app == "1.0.0"),
        "the 412 GET holds it as needing an update"
    );
    let gets = h.counts[a].gets;
    h.app_updated(a, "1.0.1");
    h.settle();
    assert_eq!(h.counts[a].gets, gets + 1, "the update re-reads it once");
    h.ping(a);
    h.advance(1_200);
    h.settle();
    assert_eq!(h.counts[a].gets, gets + 1, "and only once");
}

#[test]
fn fetch_call_answers_hints_before_start_only() {
    use crate::engine::{Done, Io, Step};
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    h.settle();
    h.ping(a);
    h.advance(1_200);
    let at = crate::model::Millis::from_u64(h.now);
    let gov = h.gov.clone();
    let op = match h.devices[a].engine.poll(at, &gov, &mut || 0) {
        Step::Io(Io::Remote(op)) => op,
        step => panic!("a fetch goes out, not {step:?}"),
    };
    assert!(
        matches!(op, crate::remote::RemoteOp::Changes { .. }),
        "a feed page goes out"
    );
    let result = h.remote.exec(&op);
    h.advance(1_800);
    h.ping(a);
    h.advance(2_000);
    let at = crate::model::Millis::from_u64(h.now);
    h.devices[a].engine.finish(at, Done::Remote(result));
    let lists = h.counts[a].lists;
    let step = h.drive(a);
    assert!(
        matches!(step, Step::Wait(_)),
        "the round ends, not {step:?}"
    );
    assert_eq!(h.counts[a].lists, lists + 1, "the late hint still fetches");
}

#[test]
fn a_listing_at_the_entry_s_version_revives_a_stale_doubt() {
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
    let body = scene("s1scene1", "body");
    let key = vault_keys().key_of(
        "manuscript/a.md",
        &crate::model::IdentOf::Id(crate::model::Ident::parse("s1scene1").expect("an id")),
    );
    let version = crate::model::Version::new("7".to_owned());
    engine.state.entries.insert(
        key.clone(),
        crate::state::Entry {
            path: "manuscript/a.md".to_owned(),
            version: version.clone(),
            stamp: crate::model::Stamp {
                counter: 7,
                device: device("daaaaaaa"),
            },
            base: crate::state::Base::Live {
                blake3: crate::model::B3::of(&body),
                size: body.len() as u64,
            },
            ident: crate::model::Ident::parse("s1scene1"),
            sealed_size: None,
        },
    );
    engine.stale_doubts.insert(key.clone());
    engine.state.pending.insert(
        key.clone(),
        crate::state::Pending {
            version: crate::model::Version::new(String::new()),
            hold: None,
        },
    );
    engine.date_doubts();
    assert!(
        engine.stale_doubts.contains(&key),
        "a listing that still hides the key revives nothing"
    );
    engine.remote_view.objects.insert(
        key.clone(),
        crate::plan::RemoteObject::Same {
            version: version.clone(),
        },
    );
    engine.date_doubts();
    assert!(
        !engine.stale_doubts.contains(&key),
        "the listed key revives"
    );
    assert!(
        !engine.state.pending.contains_key(&key),
        "the missing read's empty pending marker goes"
    );
}

#[test]
fn a_claim_never_goes_behind_a_vacate_whose_412_fetched_missing() {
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
    h.write(
        b,
        "manuscript/a.md",
        scene("s1scene1", "body by b"),
        Origin::Kalem,
    );
    h.advance(31_000);
    h.drive(b);
    let key = h.key_of("manuscript/a.md", Some("s1scene1"));
    h.remote.set_hidden(&key, true);
    h.rename(a, "manuscript/a.md", "manuscript/b.md", Origin::Kalem);
    h.write(
        a,
        "manuscript/a.md",
        scene("n1newone", "new"),
        Origin::Kalem,
    );
    h.advance(31_000);
    let puts = h.counts[a].puts;
    h.drive(a);
    let new_key = h.key_of("manuscript/a.md", Some("n1newone"));
    assert!(
        h.put_keys[a].contains(&key),
        "the vacate was tried: {:?}",
        h.put_keys[a]
    );
    assert!(
        h.counts[a].puts <= puts + 3,
        "the doubted vacate rests: {} PUTs in one drive",
        h.counts[a].puts - puts
    );
    assert!(
        !h.put_keys[a].contains(&new_key),
        "no claim went behind the vacate that never went"
    );
    h.remote.set_hidden(&key, false);
    h.ping_all();
    h.advance(61_000);
    h.settle();
    h.advance(601_000);
    h.settle();
    let remote = h.remote_files();
    assert!(
        remote.contains_key("manuscript/a.md") && remote.contains_key("manuscript/b.md"),
        "both land once the key shows, got {:?}",
        remote.keys().collect::<Vec<_>>()
    );
}

#[test]
fn a_newer_version_adopts_in_the_round_after_first_sync() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "v1 body"),
        Origin::Kalem,
    );
    h.settle();
    let b = h.add_device(true);
    h.settle();
    assert_eq!(h.counts[b].lists, 1, "B fetched once and adopted v1");
    assert_eq!(
        h.local_files(b).get("manuscript/a.md"),
        Some(&scene("s1scene1", "v1 body")),
        "B adopted v1"
    );
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "v2 body"),
        Origin::Kalem,
    );
    h.advance(31_000);
    h.drive(a);
    h.advance(601_000);
    let step = h.drive(b);
    assert_eq!(
        step,
        crate::engine::Step::Wait(Some(crate::model::Millis::from_u64(632_000))),
        "first_done wakes the follow-up fetch at once"
    );
    h.settle();
    let adopted = h.local_files(b).get("manuscript/a.md") == Some(&scene("s1scene1", "v2 body"));
    assert!(
        adopted && h.counts[b].lists == 2,
        "v2 adopts in the round after first_done (adopted={adopted} lists={})",
        h.counts[b].lists
    );
}

#[test]
fn a_newer_version_adopts_on_list_only_with_or_without_the_follow_up() {
    let mut h = Harness::new(false);
    let a = h.add_device(true);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "v1 body"),
        Origin::Kalem,
    );
    h.settle();
    let b = h.add_device(true);
    h.settle();
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "v2 body"),
        Origin::Kalem,
    );
    h.advance(31_000);
    h.drive(a);
    h.advance(601_000);
    h.settle();
    assert_eq!(
        h.local_files(b).get("manuscript/a.md"),
        Some(&scene("s1scene1", "v2 body")),
        "list-only adopts v2 either way"
    );
}

#[test]
fn a_crash_after_an_update_lifts_the_refused_reads_pause() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    h.write(a, "manuscript/a.md", scene("s1scene1", "v0"), Origin::Kalem);
    h.settle();
    h.remote.refuse_changes(500);
    h.ping(a);
    h.advance(1_200);
    h.drive(a);
    assert!(
        matches!(
            h.saved_state(a).pause,
            Some(crate::state::Pause::NoResend { .. })
        ),
        "the refused fetch pauses reads"
    );
    h.remote.clear_changes_refusal();
    h.app_updated(a, "1.0.1");
    h.crash(a);
    h.settle();
    assert!(
        h.saved_state(a).pause.is_none(),
        "the reload lifts the pause the update passed"
    );
    let lists = h.counts[a].lists;
    h.ping(a);
    h.drive(a);
    assert_eq!(h.counts[a].lists, lists, "no fetch before the hint matures");
    h.advance(1_200);
    h.drive(a);
    assert_eq!(
        h.counts[a].lists,
        lists + 1,
        "the refused-then-updated engine fetches again"
    );
}

#[test]
fn a_cached_fallback_after_a_landed_first_page_fetches_again() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    let b = h.add_device(true);
    h.write(a, "manuscript/x.md", scene("s1scene1", "x"), Origin::Kalem);
    h.advance(11_000);
    h.settle();
    h.ping(b);
    h.advance(1_200);
    h.settle();
    assert!(h.local_files(b).contains_key("manuscript/x.md"), "b has x");
    h.remote.set_page_len(1);
    h.write(a, "manuscript/y.md", scene("s2scene1", "y"), Origin::Kalem);
    h.write(a, "manuscript/z.md", scene("s3scene1", "z"), Origin::Kalem);
    h.advance(11_000);
    h.settle();
    h.ping(b);
    h.advance(1_200);
    let lists = h.counts[b].lists;
    let mut steps = 0;
    while h.counts[b].lists == lists {
        assert!(h.step(b).is_none(), "b steps to its first page");
        steps += 1;
        assert!(steps < 100, "the first page goes");
    }
    h.remote.busy_next(2, None);
    for _ in 0..12 {
        h.advance(5_000);
        h.drive(b);
    }
    let files = h.local_files(b);
    assert!(
        files.contains_key("manuscript/y.md") && files.contains_key("manuscript/z.md"),
        "b fetches again after the cached fallback"
    );
}

#[test]
fn a_parked_fetch_rescans_before_planning_a_remote_rename() {
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    let b = h.add_device(false);
    let old = "manuscript/ch1/scene.md";
    let new = "manuscript/ch2/moved.md";
    let body = scene("s1scene1", "body");
    let key = h.key_of(old, Some("s1scene1"));
    h.write(a, old, body.clone(), Origin::Kalem);
    h.advance(11_000);
    h.settle();
    h.ping(b);
    h.advance(1_200);
    h.settle();
    assert_eq!(h.local_files(b).get(old), Some(&body));

    h.rename(a, old, new, Origin::Kalem);
    h.advance(11_000);
    h.drive(a);
    assert_eq!(h.saved_state(a).entries[&key].path, new);
    assert_eq!(h.saved_state(b).entries[&key].path, old);

    let lists = h.counts[b].lists;
    let scans = h.counts[b].scans;
    h.remote.set_partitioned(true);
    h.hint(b, Hint::Retry);
    assert!(matches!(h.drive(b), Step::Wait(_)));
    assert_eq!(h.counts[b].lists, lists + 1);
    assert_eq!(h.counts[b].scans, scans + 1);
    assert!(h.devices[b].engine.local_ready);
    h.write(
        b,
        "manuscript/note.md",
        scene("s2scene1", "note"),
        Origin::Kalem,
    );
    h.delete(b, old, Origin::Other);
    h.advance(740_000);
    h.remote.set_partitioned(false);

    while !h.devices[b].engine.view_ready {
        assert!(h.step(b).is_none(), "the fetch finishes before waiting");
    }
    assert_eq!(h.counts[b].lists, lists + 2);
    assert!(
        h.devices[b].engine.plan.is_none(),
        "the old scan cannot plan"
    );
    assert!(h.step(b).is_none());
    assert!(matches!(
        h.last_local,
        Some(crate::local::LocalOp::Scan { .. })
    ));

    h.settle();
    assert_eq!(
        h.local_files(b).get(new),
        Some(&body),
        "the remote rename survives"
    );
    assert!(!h.local_files(b).contains_key(old));
    assert!(
        !h.put_keys[b].contains(&key),
        "the receiver sends no tomb for the renamed key"
    );
}

#[test]
fn s93_cached_fallback_rescans_after_the_hook_dies() {
    use crate::engine::{Event, Io};
    use crate::local::{LocalEvent, LocalOp};

    let mut h = Harness::new(false);
    let a = h.add_device(false);
    h.remote.set_partitioned(true);
    h.hint(a, Hint::Retry);
    while h.counts[a].lists == 0 {
        assert!(h.step(a).is_none(), "the first list attempt runs");
    }
    let first_scan = h.poll_step(a);
    assert!(matches!(
        first_scan,
        Step::Io(Io::Local(LocalOp::Scan { .. }))
    ));
    let now = h.at();
    h.devices[a]
        .engine
        .event(now, Event::Local(LocalEvent::HookDead));
    assert!(h.run_staged(a, first_scan).is_none());
    assert!(matches!(h.drive(a), Step::Wait(_)));
    assert!(h.devices[a].engine.local_ready);
    assert!(
        h.devices[a].engine.catch_up,
        "the in-flight scan cannot consume the hook death"
    );

    h.advance(61_000);
    assert!(h.step(a).is_none(), "the second list fails");
    assert_eq!(h.counts[a].lists, 2);
    assert!(
        h.devices[a].engine.view_ready,
        "S93 made the cached view available"
    );
    assert!(
        h.devices[a].engine.plan.is_none(),
        "the cached view waits for a fresh scan"
    );
    assert!(h.step(a).is_none());
    assert!(matches!(h.last_local, Some(LocalOp::Scan { .. })));
    assert!(!h.devices[a].engine.catch_up);
    assert!(h.step(a).is_none(), "the replacement scan's read finishes");
    assert!(h.devices[a].engine.plan.is_some());
}

#[test]
fn a_crash_after_an_update_releases_the_older_apps_parks() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    let b = h.add_device(true);
    h.write(a, "manuscript/c.md", scene("s3scene1", "c1"), Origin::Kalem);
    h.advance(11_000);
    h.settle();
    h.ping(b);
    h.advance(1_200);
    h.settle();
    let kc = h.key_of("manuscript/c.md", Some("s3scene1"));
    h.write(a, "manuscript/c.md", scene("s3scene1", "c2"), Origin::Kalem);
    h.advance(11_000);
    h.settle();
    h.remote.refuse_key(&kc, 500, None);
    h.ping(b);
    h.advance(1_200);
    h.drive(b);
    assert!(
        h.saved_state(b)
            .parked
            .contains_key(&(kc.clone(), Lane::Reads)),
        "b's reads park"
    );
    let ka = h.key_of("manuscript/a.md", Some("s1scene1"));
    h.remote.refuse_key(&ka, 400, None);
    h.write(a, "manuscript/a.md", scene("s1scene1", "v1"), Origin::Kalem);
    h.advance(11_000);
    h.drive(a);
    assert!(
        h.saved_state(a)
            .parked
            .contains_key(&(ka.clone(), Lane::Writes)),
        "a's writes park"
    );
    h.remote.clear_key_refusal(&kc);
    h.remote.clear_key_refusal(&ka);
    h.app_updated(a, "1.0.1");
    h.app_updated(b, "1.0.1");
    h.crash(a);
    h.crash(b);
    h.advance(31_000);
    h.write(a, "manuscript/a.md", scene("s1scene1", "v2"), Origin::Kalem);
    h.advance(11_000);
    h.settle();
    h.ping(b);
    h.advance(1_200);
    h.settle();
    assert!(h.saved_state(a).parked.is_empty(), "a's park released");
    assert!(h.saved_state(b).parked.is_empty(), "b's park released");
    assert_eq!(
        h.remote_files().get("manuscript/a.md"),
        Some(&scene("s1scene1", "v2")),
        "a's scene lands after the update"
    );
    assert_eq!(
        h.local_files(b).get("manuscript/c.md"),
        Some(&scene("s3scene1", "c2")),
        "b reads c's version after the update"
    );
}

#[test]
fn a_restart_relanding_first_done_forces_no_follow_up_fetch() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    h.write(a, "manuscript/a.md", scene("s1scene1", "v0"), Origin::Kalem);
    h.settle();
    h.crash(a);
    h.drive(a);
    let lists = h.counts[a].lists;
    assert_eq!(lists, 2, "the boot round fetches once");
    h.drive(a);
    h.drive(a);
    assert_eq!(
        h.counts[a].lists, lists,
        "the re-landing forces no second fetch"
    );
}

#[test]
fn a_crash_with_no_update_keeps_the_refused_reads_pause() {
    let mut h = Harness::new(true);
    let a = h.add_device(true);
    h.write(a, "manuscript/a.md", scene("s1scene1", "v0"), Origin::Kalem);
    h.settle();
    h.remote.refuse_changes(500);
    h.ping(a);
    h.advance(1_200);
    h.drive(a);
    assert!(
        matches!(
            h.saved_state(a).pause,
            Some(crate::state::Pause::NoResend { .. })
        ),
        "the refused fetch pauses reads"
    );
    h.crash(a);
    h.settle();
    assert!(
        matches!(
            h.saved_state(a).pause,
            Some(crate::state::Pause::NoResend { .. })
        ),
        "no update: the pause sticks"
    );
}

#[test]
fn a_412_proved_stale_get_over_an_entry_idles_its_push() {
    let mut h = Harness::new(true);
    let a = h.add_device(false);
    let b = h.add_device(false);
    h.write(a, "manuscript/a.md", scene("s1scene1", "v1"), Origin::Kalem);
    h.advance(11_000);
    h.settle();
    h.ping(b);
    h.advance(1_200);
    h.settle();
    h.write(b, "manuscript/a.md", scene("s1scene1", "v2"), Origin::Kalem);
    h.advance(11_000);
    h.settle();
    let key = h.key_of("manuscript/a.md", Some("s1scene1"));
    h.remote.set_hidden(&key, true);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "v1b"),
        Origin::Kalem,
    );
    h.advance(11_000);
    let puts = h.counts[a].puts;
    for _ in 0..6 {
        h.drive(a);
        h.advance(2_000);
    }
    assert_eq!(
        h.counts[a].puts,
        puts + 1,
        "one PUT, then the push idles until a change"
    );
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "v1c"),
        Origin::Kalem,
    );
    h.advance(11_000);
    h.drive(a);
    assert_eq!(h.counts[a].puts, puts + 2, "a change pushes again");

    let gets = h.counts[a].gets;
    h.remote.set_hidden(&key, false);
    h.ping(a);
    h.advance(1_200);
    h.drive(a);
    assert!(h.counts[a].gets > gets, "healing reopens the pending key");
}

#[test]
fn a_412_get_returning_the_put_version_does_not_rearm_the_due() {
    for (hosted, heal) in [(true, true), (true, false), (false, true)] {
        let mut h = Harness::new(hosted);
        let a = h.add_device(false);
        let b = h.add_device(false);
        let path = "manuscript/a.md";
        let base = scene("s1scene1", "base");
        h.write(a, path, base.clone(), Origin::Kalem);
        h.advance(11_000);
        h.drive(a);
        h.drive(b);
        assert_eq!(h.local_files(b).get(path), Some(&base));

        let theirs = scene("s1scene1", "vault edit");
        if hosted {
            h.remote.set_list_lag(true);
        }
        h.write(b, path, theirs.clone(), Origin::Kalem);
        h.advance(11_000);
        h.drive(b);
        assert_eq!(h.remote_files().get(path), Some(&theirs));
        let key = h.key_of(path, Some("s1scene1"));
        let base_version = h.saved_state(a).entries[&key].version.clone();
        h.remote.set_serve_old(&key, true);

        let ours = scene("s1scene1", "local edit");
        h.write(a, path, ours.clone(), Origin::Kalem);
        h.advance(11_000);
        let puts = h.counts[a].puts;
        let gets = h.counts[a].gets;
        let step = h.drive_bounded(a, 48);
        assert_eq!(h.counts[a].puts, puts + 1, "one refused write");
        assert_eq!(h.counts[a].gets, gets + 1, "one stale read");
        assert!(matches!(step, Step::Wait(Some(wake)) if wake > h.at()));
        assert_eq!(h.local_files(a).get(path), Some(&ours));
        assert_eq!(
            h.remote_files().get(path),
            Some(&base),
            "the fault is active"
        );

        if heal {
            h.remote.set_serve_old(&key, false);
        }
        let lists = h.counts[a].lists;
        let recheck_wake = if hosted {
            h.advance(59_000);
            let waiting = h.drive(a);
            assert_eq!(h.counts[a].lists, lists, "no early hosted recheck");
            let by = h.at().as_u64() + 2_000;
            h.advance(2_000);
            Some((waiting, by))
        } else {
            h.ping(a);
            h.advance(61_000);
            None
        };
        h.drive(a);
        assert!(
            h.counts[a].lists > lists,
            "the stale park schedules a fetch"
        );
        assert!(
            h.counts[a].gets > gets + 1,
            "the fetch reopens the stale key"
        );
        if let Some((waiting, by)) = recheck_wake {
            assert!(matches!(waiting, Step::Wait(Some(wake)) if wake.as_u64() <= by));
        }
        if !heal {
            let lists = h.counts[a].lists;
            let rechecked_puts = h.counts[a].puts;
            assert!(
                rechecked_puts <= puts + 2,
                "at most one retry after recheck"
            );
            h.advance(61_000);
            h.drive(a);
            assert_eq!(h.counts[a].lists, lists, "the stale recheck is one-shot");
            assert_eq!(h.counts[a].puts, rechecked_puts, "no further write retry");
            continue;
        }
        let settled = h.saved_state(a);
        assert!(!settled.pending.contains_key(&key));
        assert_ne!(settled.entries[&key].version, base_version);
        assert!(
            h.local_files(a).get(path) == Some(&ours) || h.conflict_copies(a).contains(&ours),
            "the fresh read resolves the race with the writer's edit kept"
        );
    }
}

#[test]
fn a_412_get_that_fails_to_open_sends_no_second_push() {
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
    let lists = h.counts[a].lists;
    h.drive(a);
    h.drive(a);
    assert_eq!(h.counts[a].puts, 2, "the tomb pushes once, then 412s");
    assert_eq!(h.counts[a].gets, 1, "one 412-GET, no fetch GETs");
    assert_eq!(h.counts[a].lists, lists, "no fetch ran");
    let saved = h.saved_state(a);
    assert!(
        matches!(
            saved.pending.get(&key).map(|pending| &pending.hold),
            Some(Some(PendingHold::Unopenable))
        ),
        "the key holds unopenable"
    );
    h.drive(a);
    h.drive(a);
    assert_eq!(
        h.counts[a].puts, 2,
        "no second tomb after the unopenable GET"
    );
    assert_eq!(h.counts[a].gets, 1, "no second GET either");
}

#[test]
fn retry_gets_a_412_left_unopenable_again() {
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
    assert_eq!(h.counts[a].puts, 2, "the tomb pushes once, then 412s");
    assert_eq!(h.counts[a].gets, 1, "one 412-GET, no fetch GETs");
    h.hint(a, Hint::Retry);
    h.drive(a);
    h.drive(a);
    assert_eq!(
        h.counts[a].gets, 2,
        "Retry GETs the unopenable version again"
    );
    assert_eq!(
        h.counts[a].puts, 2,
        "no second tomb after the failed re-GET"
    );
    let saved = h.saved_state(a);
    assert!(
        matches!(
            saved.pending.get(&key).map(|pending| &pending.hold),
            Some(Some(PendingHold::Unopenable))
        ),
        "the key still holds unopenable"
    );
}

#[test]
fn a_partitioned_fetch_plans_on_the_cached_view() {
    let mut h = Harness::new(false);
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
    h.remote.set_partitioned(true);
    h.write(
        a,
        "manuscript/a.md",
        scene("s1scene1", "body plus"),
        Origin::Kalem,
    );
    for _ in 0..6 {
        h.advance(61_000);
        h.drive(a);
    }
    assert!(
        h.counts[a].puts >= 2,
        "the change attempts under partition, got {} puts",
        h.counts[a].puts
    );
}

#[test]
fn an_unproven_missing_page_waits_for_the_read_schedule() {
    use crate::engine::{Io, Stage};
    use crate::local::{HistoryIo, LocalOp};
    use crate::remote::Fault;

    let mut h = Harness::new(true);
    h.remote = MemRemote::hosted_with_epoch();
    let a = h.add_device(false);
    let now = h.at();
    let mut reads = 0;
    for _ in 0..30 {
        match h.poll_step(a) {
            Step::Io(Io::Remote(RemoteOp::Changes { .. })) => {
                reads += 1;
                assert!(
                    reads <= 2,
                    "read re-emitted before the next scheduled retry"
                );
                let engine = &mut h.devices[a].engine;
                assert!(engine.finish_remote(now, Err(Fault::NotFound).into()));
                assert_eq!(engine.stage == Stage::Fetch, reads == 1);
            }
            Step::Wait(Some(at)) if at == now => {
                assert_eq!(reads, 2);
                assert!(!h.devices[a].engine.fetch_needed(now));
                let sweep = h.poll_step(a);
                assert!(
                    matches!(
                        &sweep,
                        Step::Io(Io::Local(LocalOp::History(HistoryIo::Sweep(_))))
                    ),
                    "only the startup sweep may wake before the retry: {sweep:?}"
                );
                assert!(h.run_staged(a, sweep).is_none());
            }
            Step::Wait(Some(at)) => {
                assert!(at > now);
                assert_eq!(reads, 2);
                let engine = &h.devices[a].engine;
                assert!(!engine.fetch_needed(now));
                assert!(engine.fetch_needed(at));
                return;
            }
            step => assert!(h.run_staged(a, step).is_none()),
        }
    }
    panic!("the first-proof read did not defer its retry");
}

#[test]
fn an_epoch_change_on_each_read_holds_the_vault() {
    use crate::engine::{GetSlot, Outstanding, RoundStage, Stage};
    use crate::model::{Cursor, ProofEpoch, Version};
    use crate::remote::{Body, RemoteResult, Reply};

    let mut h = Harness::new(true);
    let key = h.key_of("manuscript/a.md", Some("s1scene1"));
    for (out, reply) in [
        (
            Outstanding::List,
            Reply::Listed {
                items: vec![],
                next: None,
                cursor: None,
            },
        ),
        (
            Outstanding::Changes,
            Reply::Changes {
                items: vec![],
                cursor: Cursor::new("1".to_owned()),
                more: false,
            },
        ),
        (
            Outstanding::Get(GetSlot::Fetch(key)),
            Reply::Object {
                version: Version::new("1".to_owned()),
                parts: 1,
                body: Body::inline(vec![]),
            },
        ),
    ] {
        let a = h.add_device(false);
        let now = h.at();
        let engine = &mut h.devices[a].engine;
        engine.stage = Stage::Fetch;
        engine.proof_epoch = ProofEpoch::parse("before");
        engine.outstanding = Some(out);
        assert!(!engine.finish_remote(
            now,
            RemoteResult {
                account_stamp: None,
                charged: 0,
                epoch: ProofEpoch::parse("after"),
                result: Ok(reply),
                budget_key: None,
            }
        ));
        let status = engine.status(&h.gov);
        assert!(status.epoch_held, "the proof-epoch hold is visible");
        assert!(!status.relist_paused, "epoch hold is not a relist pause");
        assert_eq!(status.stage, RoundStage::Idle);
        assert!(matches!(h.poll_step(a), Step::Wait(None)));
    }
}

#[test]
fn readpath_expired_cursor_relist_keeps_its_list_after_overlay_failure() {
    use crate::engine::{FetchMode, Stage};
    use crate::model::{Cursor, Millis};
    use crate::remote::{Fault, Reply};

    let mut engine = bare_engine();
    engine.gov_hosted = true;
    engine.caps.needs_write_epoch = true;
    let now = Millis::from_u64(10_000);
    engine.start_round(now, true);
    engine.complete_page(now, Err(Fault::CursorExpired), false);
    engine.complete_page(
        now,
        Ok(Reply::Listed {
            items: vec![],
            next: None,
            cursor: Some(Cursor::new("listing".into())),
        }),
        true,
    );
    engine.complete_page(
        now,
        Ok(Reply::Changes {
            items: vec![],
            cursor: Cursor::new("overlay".into()),
            more: true,
        }),
        false,
    );
    for _ in 0..2 {
        engine.complete_page(now, Err(Fault::Lost), false);
    }
    assert_eq!(engine.stage, Stage::Local);
    assert!(engine.state.cursor.is_none());
    engine.start_round(now, true);
    assert_eq!(engine.fetch.as_ref().unwrap().mode, FetchMode::List);
    assert!(!engine.relist_paused);
}

#[test]
fn readpath_entry_learned_from_a_read_owes_a_save() {
    use crate::{
        model::{IdentOf, ProofEpoch, Stamp, Version},
        state::{Base, Entry},
    };

    let mut engine = bare_engine();
    engine.caps.needs_write_epoch = true;
    engine.proof_epoch = ProofEpoch::parse("test");
    let key = engine.keys.key_of("notes/story.md", &IdentOf::NoId);
    let entry = Entry {
        path: "notes/story.md".into(),
        version: Version::new("new".into()),
        stamp: Stamp {
            device: device("dbbbbbbb"),
            counter: 8,
        },
        base: Base::Tomb,
        ident: None,
        sealed_size: None,
    };
    engine.put_entry(crate::model::Millis::from_u64(0), &key, entry);
    engine.abort_round();
    assert!(engine.live_save_owed);
}

#[test]
fn readpath_failed_relists_and_a_paced_410_share_one_grant() {
    use crate::engine::{FetchMode, FetchState, Io, Outstanding};
    use crate::gov::{BULK_BASE, DAY_BUDGET, Governor, Policy};
    use crate::model::Cursor;
    use crate::remote::{Fault, Prefix};

    let mut h = Harness::new(true);
    h.gov = Governor::with_policy(Policy::Hosted);
    let a = h.add_device(false);
    let now = h.at();
    let op = RemoteOp::Changes {
        prefix: Prefix::F,
        since: Some(Cursor::new("expired".into())),
    };
    {
        let engine = &mut h.devices[a].engine;
        engine.gov_hosted = true;
        engine.start_round(now, true);
        engine.outstanding = Some(Outstanding::Changes);
    }
    h.run_staged(a, Step::Io(Io::Remote(op.clone())));
    let engine = &mut h.devices[a].engine;
    for _ in 0..3 {
        assert_eq!(engine.fetch.as_ref().unwrap().mode, FetchMode::List);
        for _ in 0..2 {
            engine.complete_page(now, Err(Fault::Lost), true);
        }
        engine.start_round(now, true);
    }

    engine.fetch = Some(FetchState::new(FetchMode::Changes, false));
    engine.outstanding = Some(Outstanding::Changes);
    h.run_staged(a, Step::Io(Io::Remote(op.clone())));
    let status = h.devices[a].engine.status(&h.gov);
    assert!(status.relist_paused);
    assert!(!status.epoch_held);

    assert_eq!(h.gov.day_used(now), 2);
    for _ in 2..DAY_BUDGET + BULK_BASE - 1 {
        h.gov
            .report_remote(now, &op, &Err(Fault::NotFound), &mut || 0);
    }
    assert!(!h.gov.day_spent(now), "the eligible 410 granted allowance");
    h.gov
        .report_remote(now, &op, &Err(Fault::NotFound), &mut || 0);
    assert!(
        h.gov.day_spent(now),
        "the paced 410 granted no extra allowance"
    );
}

#[test]
fn readpath_a_raw_404_page_waits_before_retry() {
    assert_bad_page_retries(Err(crate::remote::Fault::NotFound));
}

#[test]
fn readpath_a_list_410_waits_before_retry() {
    assert_bad_page_retries(Err(crate::remote::Fault::CursorExpired));
}

#[test]
fn readpath_a_wrong_page_reply_waits_before_retry() {
    assert_bad_page_retries(Ok(crate::remote::Reply::Changes {
        items: vec![],
        cursor: crate::model::Cursor::new("wrong-page".into()),
        more: false,
    }));
}

#[test]
fn readpath_a_null_list_cursor_waits_before_retry() {
    assert_bad_page_retries(Ok(crate::remote::Reply::Listed {
        items: vec![],
        cursor: None,
        next: None,
    }));
}

#[test]
fn readpath_a_read_side_409_waits_before_retry() {
    assert_bad_page_retries(Err(crate::remote::Fault::StaleTip));
}

fn assert_bad_page_retries(bad: Result<crate::remote::Reply, crate::remote::Fault>) {
    use crate::engine::{Io, Stage};
    use crate::model::{Cursor, Millis};

    let now = Millis::from_u64(10_000);
    let mut engine = bare_engine();
    engine.caps.needs_write_epoch = true;
    engine.relist_owed = Some(crate::engine::RelistWhy::ExpiredCursor);
    let prior_cursor = Cursor::new("saved".into());
    engine.state.cursor = Some(prior_cursor.clone());
    let mut gov = crate::gov::Governor::new();
    engine.start_round(now, true);
    let Step::Io(Io::Remote(op @ RemoteOp::List { after: None, .. })) =
        engine.poll(now, &gov, &mut || 0)
    else {
        panic!("first List is owed");
    };
    gov.report_remote(now, &op, &bad, &mut || 0);
    engine.finish(now, crate::engine::Done::Remote(bad));
    assert_eq!(engine.stage, Stage::Fetch);
    assert!(!engine.view_ready);
    assert_eq!(engine.fetch_start, now.as_u64());
    assert_eq!(engine.state.cursor.as_ref(), Some(&prior_cursor));
    engine.local_ready = true;
    let Step::Wait(Some(retry)) = engine.poll(now, &gov, &mut || 0) else {
        panic!("an unsuccessful page must wait before re-emitting");
    };
    assert!(retry > now);
    assert!(matches!(
        engine.poll(retry, &gov, &mut || 0),
        Step::Io(Io::Remote(RemoteOp::List { after: None, .. }))
    ));
}

#[test]
fn readpath_lost_page_preserves_attempt_until_the_second_failure() {
    use crate::engine::{RelistWhy, Stage};
    use crate::model::{Cursor, Millis};
    use crate::remote::Fault;

    let mut engine = bare_engine();
    let start = Millis::from_u64(10_000);
    let later = Millis::from_u64(12_000);
    let cursor = Cursor::new("before".into());
    engine.state.cursor = Some(cursor.clone());
    engine.relist_owed = Some(RelistWhy::ExpiredCursor);
    engine.start_round(start, true);
    engine.fetch_forced = false;
    engine.complete_page(later, Err(Fault::Lost), true);
    assert_eq!(engine.stage, Stage::Fetch);
    assert_eq!(engine.fetch_start, start.as_u64());
    assert!(!engine.view_ready);
    assert!(matches!(
        engine.next_fetch_op(),
        Some(RemoteOp::List { after: None, .. })
    ));
    engine.complete_page(later, Err(Fault::Lost), true);
    assert_eq!(engine.stage, Stage::Local);
    assert!(engine.fetch.is_none());
    assert_eq!(engine.state.cursor, Some(cursor));
    assert!(matches!(engine.relist_owed, Some(RelistWhy::ExpiredCursor)));
    assert!(!engine.fetch_forced);
}

#[test]
fn readpath_410_overlays_share_the_fetch_restart_budget() {
    use crate::engine::{RelistWhy, Stage};
    use crate::model::{Cursor, Millis};
    use crate::remote::{Fault, Reply};

    let mut engine = bare_engine();
    engine.caps.needs_write_epoch = true;
    let now = Millis::from_u64(10_000);
    engine.start_round(now, true);
    for retry in 0..=3 {
        engine.complete_page(now, Err(Fault::CursorExpired), false);
        assert!(matches!(engine.relist_owed, Some(RelistWhy::ExpiredCursor)));
        if retry < 3 {
            assert!(matches!(
                engine.next_fetch_op(),
                Some(RemoteOp::List { after: None, .. })
            ));
            engine.complete_page(
                now,
                Ok(Reply::Listed {
                    items: vec![],
                    next: None,
                    cursor: Some(Cursor::new(format!("anchor-{retry}"))),
                }),
                true,
            );
            assert!(matches!(
                engine.next_fetch_op(),
                Some(RemoteOp::Changes { .. })
            ));
        }
    }
    assert_eq!(engine.stage, Stage::Local);
    assert!(engine.fetch.is_none());
    assert!(engine.state.cursor.is_none());
    assert!(engine.page_retry_after.is_some_and(|at| at > now));
}

#[test]
fn readpath_a_hot_key_gets_only_three_fetch_restarts() {
    use crate::engine::Stage;
    use crate::model::{Cursor, IdentOf, Millis, Version};
    use crate::remote::{Body, Change, Listed, Reply};

    let mut engine = bare_engine();
    engine.caps.needs_write_epoch = true;
    engine.epoch_reconciling = true;
    let now = Millis::from_u64(10_000);
    let key = engine.keys.key_of("notes/hot.md", &IdentOf::NoId);
    engine.start_round(now, true);
    engine.complete_page(
        now,
        Ok(Reply::Listed {
            items: vec![],
            next: None,
            cursor: Some(Cursor::new("listed-anchor".into())),
        }),
        true,
    );
    for retry in 0..=3 {
        engine.complete_page(
            now,
            Ok(Reply::Changes {
                items: vec![Change::Now(Listed {
                    key: key.clone(),
                    version: Version::new(format!("listed-{retry}")),
                    size: 1,
                    hash: None,
                    parts: 1,
                })],
                cursor: Cursor::new(format!("cut-{retry}")),
                more: false,
            }),
            false,
        );
        assert!(matches!(
            engine.next_fetch_op(),
            Some(RemoteOp::Get { key: got }) if got == key
        ));
        engine.complete_fetch_get(
            now,
            key.clone(),
            Ok(Reply::Object {
                version: Version::new(format!("served-{retry}")),
                parts: 1,
                body: Body::inline(vec![0]),
            }),
            false,
        );
        if retry < 3 {
            assert!(matches!(
                engine.next_fetch_op(),
                Some(RemoteOp::Changes { .. })
            ));
        }
    }
    assert_eq!(engine.stage, Stage::Local);
    assert!(engine.fetch.is_none());
    assert!(engine.state.cursor.is_none());
    assert!(engine.page_retry_after.is_some_and(|at| at > now));
}

#[test]
fn batch_b_unknown_bad_pages_keep_a_cold_pending_without_planning_its_old_entry() {
    use crate::{remote::Fault, state::Pending};

    let mut h = Harness::new(true);
    let dev = h.add_device(false);
    let path = "research/Story.txt";
    let key = h.key_of(path, None);
    h.write(dev, path, b"adopted".to_vec(), Origin::Kalem);
    h.advance(11_000);
    h.drive(dev);
    let mut state = h.saved_state(dev);
    assert!(state.entries.contains_key(&key));
    let expected = crate::model::Version::new("pending".into());
    state.pending.insert(
        key.clone(),
        Pending {
            version: expected.clone(),
            hold: None,
        },
    );
    h.saved[dev].0 = state.to_json().into_bytes();
    h.crash(dev);
    let now = h.at();
    let engine = &mut h.devices[dev].engine;
    engine.start_round(now, true);
    engine.complete_page(now, Err(Fault::Lost), false);
    engine.complete_page(now, Err(Fault::Lost), false);

    let object = &engine.remote_view.objects[&key];
    assert_eq!(object.version(), &expected);
    assert!(!matches!(object, crate::plan::RemoteObject::Same { .. }));
    assert_eq!(engine.state.pending[&key].version, expected);
}

#[test]
fn batch_b_unknown_first_sync_waits_for_a_cold_pending_without_an_entry() {
    use crate::state::Pending;

    let mut h = Harness::new(true);
    let dev = h.add_device(true);
    let key = h.key_of("research/Unopened.txt", None);
    let engine = &mut h.devices[dev].engine;
    engine.state.pending.insert(
        key,
        Pending {
            version: crate::model::Version::new("unopened".into()),
            hold: None,
        },
    );
    engine.build_cached_view();
    assert!(!engine.first_sync_quiet(&crate::plan::Plan::empty(Default::default())));
}

#[test]
fn entry_less_held_holder_keeps_its_path_in_a_cached_round() {
    use crate::model::{B3, Ident, Stamp};
    use crate::remote::{Cond, Reply};
    use crate::state::PendingHold;

    let mut h = Harness::new(true);
    let dev = h.add_device(false);
    let path = "manuscript/scene0.md";
    let moved = "manuscript/scene1.md";
    let holder = scene("s7note7", "held words");
    let dependent = scene("s5new5", "waiting words");
    let held_key = h.key_of(path, Some("s7note7"));
    let new_key = h.key_of(path, Some("s5new5"));
    let held_version = h.plant_file(&held_key, path, Ident::parse("s7note7"), holder.clone());
    h.remote.set_corrupt(&held_key, true);
    h.plant_file(&new_key, path, Ident::parse("s5new5"), dependent.clone());
    h.write(dev, path, holder.clone(), Origin::Other);
    h.drive(dev);
    assert_eq!(h.local_files(dev).get(path), Some(&holder), "fetched round");
    let state = h.devices[dev].engine.state();
    assert!(!state.entries.contains_key(&held_key));
    assert_eq!(state.pending[&held_key].hold, Some(PendingHold::Unopenable));
    assert_eq!(state.pending[&new_key].hold, Some(PendingHold::Frozen));

    let lists = h.counts[dev].lists;
    let scans = h.counts[dev].scans;
    h.advance(crate::sched::SCAN_EVERY_MS);
    h.drive(dev);
    assert_eq!(
        h.counts[dev].lists, lists,
        "the cadence round uses the cache"
    );
    assert!(h.counts[dev].scans > scans);
    assert_eq!(h.local_files(dev).get(path), Some(&holder), "cached round");

    h.remote.set_corrupt(&held_key, false);
    let original_stamp = Stamp {
        counter: 1,
        device: device("dbbbbbbb"),
    };
    let meta = crate::meta::FileMeta {
        path: moved.to_owned(),
        stamp: Stamp {
            counter: 2,
            device: original_stamp.device.clone(),
        },
        base: Some(original_stamp),
        size: holder.len() as u64,
        blake3: B3::of(&holder),
        deflate: false,
        blob: None,
        ident: Ident::parse("s7note7"),
        rule: crate::meta::RULE,
    };
    let body = crate::vault::seal_file(&h.keys, &held_key, &meta, &holder).expect("seal the move");
    assert!(matches!(
        h.remote.exec(&RemoteOp::Put {
            epoch: None,
            key: held_key.clone(),
            cond: Cond::IfMatch(held_version),
            body,
        }),
        Ok(Reply::Stored { .. })
    ));
    h.ping(dev);
    h.advance(1_200);
    h.drive(dev);
    let local = h.local_files(dev);
    assert_eq!(local.get(moved), Some(&holder));
    assert_eq!(local.get(path), Some(&dependent));
    assert!(!h.devices[dev].engine.state().pending.contains_key(&new_key));
}
