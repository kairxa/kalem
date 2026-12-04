use super::publisher_canary::supply_account_view;
use super::*;
use crate::sync::history_capture::replay::{Anchor, Queued};

const PROMPT_MS: u64 = 30_000;

pub(super) fn tick_timers_until(
    profile: &Profile,
    clock: &VClock,
    limit_ms: u64,
    mut done: impl FnMut() -> bool,
) -> Option<u64> {
    let mut elapsed = 0;
    loop {
        settled_after_refresh(profile);
        if done() {
            return Some(elapsed);
        }
        if elapsed >= limit_ms {
            return None;
        }
        clock.advance(TICK_MS);
        elapsed += TICK_MS;
    }
}

pub(super) fn settled_after_refresh(profile: &Profile) {
    profile.handle.refresh();
    assert!(
        profile.handle.settled(Duration::from_secs(60)),
        "the worker never settled after a refresh"
    );
}

fn state_of(w: &World, rpid: &str) -> kalem_sync_engine::state::SyncState {
    store::read_vault(&StdFs, &w.a.paths.vault(&w.account, rpid).unwrap())
        .unwrap()
        .expect("the book's state has been saved")
}

fn consent(w: &World, project: &Project) {
    let nonce = w.a.snapshot().book.unwrap().binding_nonce.unwrap();
    let (done, reply) = mpsc::channel();
    w.a.handle.send(Msg::HistoryConsent {
        shared: project.shared(),
        binding_nonce: nonce,
        on: true,
        done,
    });
    let mut answer = None;
    tick_until(&[&w.a], &w.clock, "History consent is acknowledged", || {
        answer = reply.try_recv().ok();
        answer.is_some()
    });
    answer.unwrap().expect("History turns on");
}

fn edit_and_settle(w: &World, project: &mut Project, scene: &str, body: &str) {
    let typed = w.clock.now();
    write_scene(project, scene, body);
    tick_until(&[&w.a], &w.clock, "the live write settled", || {
        w.a.snapshot().book.is_some_and(|book| {
            book.keys == SyncKeys::Ok
                && !book.local_pending
                && book.last_settled.is_some_and(|at| at > typed.as_u64())
                && book.history_publication.pending_uploads == 0
        })
    });
}

fn close(w: &World, project: Project) {
    let (done, heard) = mpsc::channel();
    w.a.handle.send(Msg::Close {
        shared: project.shared(),
        deadline: Instant::now() + Duration::from_secs(5),
        done,
    });
    heard
        .recv_timeout(Duration::from_secs(20))
        .expect("the close is heard");
    project.close().unwrap();
}

fn published_promptly(
    w: &World,
    rpid: &str,
    project: &mut Project,
    title: &str,
    what: &str,
) -> Vec<&'static str> {
    let head = |state: &kalem_sync_engine::state::SyncState| {
        state
            .history
            .heads
            .get(&state.device)
            .filter(|head| head.archive_complete)
            .map(|head| head.evidence.key.clone())
    };
    let before = head(&state_of(w, rpid));
    let ops_from = w.a.ops().len();
    project.history_snapshot(Some(title)).unwrap();
    let took = tick_timers_until(&w.a, &w.clock, PROMPT_MS, || {
        let state = state_of(w, rpid);
        head(&state).is_some()
            && head(&state) != before
            && w.a
                .snapshot()
                .book
                .is_some_and(|book| book.history_publication.pending_uploads == 0)
    });
    let ops = w.a.ops()[ops_from..].to_vec();
    let book = w.a.snapshot().book.unwrap();
    assert!(
        took.is_some(),
        "{what}: the version was not published and confirmed within {PROMPT_MS} ms with no \
         nudge: stage={:?} wait={:?} stop={:?} pending={} ops since the snapshot={ops:?}",
        book.stage,
        book.history_wait,
        book.write_stop,
        book.history_publication.pending_uploads,
    );
    ops
}

#[test]
fn r3_a_version_publishes_promptly_while_its_own_creates_move_the_feed() {
    let rpid_cell: Arc<Mutex<Option<String>>> = Arc::default();
    let (created, creates) = mpsc::channel::<()>();
    let creates = Mutex::new(creates);
    let moved = AtomicU64::new(0);
    let cell = Arc::clone(&rpid_cell);
    let socket = crate::sync::stub::WsStub::start(move |mut peer| {
        peer.send(r#"{"t":"hello","vaults":{},"account":null,"notices":"r7"}"#);
        peer.record_until_close_with(|peer| {
            while creates.lock().unwrap().try_recv().is_ok() {
                let n = moved.fetch_add(1, Ordering::SeqCst) + 1;
                let vault = cell.lock().unwrap().clone().unwrap();
                peer.send(&format!(
                    r#"{{"t":"changed","vault":"{vault}","cursor":"moved-{n}","by":"d"}}"#
                ));
            }
        });
    });
    let Some(mut w) = world_in(false, "Book one", "kitab", Some(socket.url()), |project| {
        add_scene(project, "History scene", "Baseline.\n")
    }) else {
        return;
    };
    supply_account_view(&w);
    let root_a = w.root_a.clone();
    let scene = w.scene.clone();
    let mut project_a = std::mem::replace(
        &mut w.project_a,
        Project::create(&w.tmp.path().join("placeholder"), "Placeholder").unwrap(),
    );
    set_history(&mut project_a, &root_a.with_extension("history"));
    consent(&w, &project_a);
    edit_and_settle(&w, &mut project_a, &scene, "Archived line.\n");
    let rpid = w.rpid.clone();
    published_promptly(&w, &rpid, &mut project_a, "Staging archive", "book 1");
    close(&w, project_a);

    let root = w.tmp.path().join("kitab-two-a");
    let mut project = Project::create(&root, "Book two").unwrap();
    let scene = add_scene(&mut project, "Download scene", "Synthetic baseline.\n");
    set_history(&mut project, &root.with_extension("history"));
    project.close().unwrap();
    let mut project = Project::open(&root).unwrap();
    set_history(&mut project, &root.with_extension("history"));
    enable(&w.a, &root, &project);
    tick_until(&[&w.a], &w.clock, "book 2's first round", || {
        let s = w.a.snapshot();
        settled(&s) && s.enable == SyncEnable::Idle
    });
    let rpid = store::binding_of(&StdFs, &w.a.paths, &w.account, &store::root_key(&root))
        .unwrap()
        .expect("book 2 is bound")
        .rpid;
    consent(&w, &project);
    edit_and_settle(&w, &mut project, &scene, "Archived line for book two.\n");
    *rpid_cell.lock().unwrap() = Some(rpid.clone());
    *w.a.gate.after_history_create.lock().unwrap() = Some(created);
    let ops = published_promptly(&w, &rpid, &mut project, "Staging book two", "book 2");
    let creates = ops.iter().filter(|op| **op == "HistoryBlobCreate").count();
    assert!(
        creates >= 2 && ops.contains(&"Changes"),
        "book 2's version had its own creates interrupted by feed rounds: {ops:?}"
    );
    *w.a.gate.after_history_create.lock().unwrap() = None;
    w.a.slot.shutdown();
    w.b.slot.shutdown();
    project.close().unwrap();
    w.project_a.close().unwrap();
}

fn confirmed_and_requeued() -> Option<(World, String)> {
    let mut w = world(false, "Book one", |project| {
        add_scene(project, "History scene", "Baseline.\n")
    })?;
    supply_account_view(&w);
    let root_a = w.root_a.clone();
    let scene = w.scene.clone();
    let mut project_a = std::mem::replace(
        &mut w.project_a,
        Project::create(&w.tmp.path().join("placeholder"), "Placeholder").unwrap(),
    );
    set_history(&mut project_a, &root_a.with_extension("history"));
    consent(&w, &project_a);
    edit_and_settle(&w, &mut project_a, &scene, "Archived line.\n");
    let rpid = w.rpid.clone();
    published_promptly(&w, &rpid, &mut project_a, "Confirmed version", "book 1");
    let saved = std::fs::read(w.a.paths.vault(&w.account, &rpid).unwrap()).unwrap();
    let saved: serde_json::Value = serde_json::from_slice(&saved).unwrap();
    let confirmed = saved["historyRead"]["published"]["oid"]
        .as_str()
        .expect("the confirmation is saved")
        .to_owned();
    close(&w, project_a);

    let key = store::root_key(&root_a);
    let mut binding = store::binding_of(&StdFs, &w.a.paths, &w.account, &key)
        .unwrap()
        .expect("book 1 is bound");
    let interval = binding.history.take().expect("History is on");
    let mut replay = interval.replay.clone();
    assert!(replay.queue.is_empty(), "dequeued before the edit");
    replay.queue.push(Queued {
        oid: Anchor(git2::Oid::from_str(&confirmed).unwrap()),
        gap: None,
    });
    let scope = CheckpointBinding {
        account: w.account.clone(),
        rpid: binding.rpid.clone(),
        project_id: binding.project_id.clone(),
        repository: interval.repository.clone(),
        interval: interval.id,
    };
    assert!(store::save_history_replay(&StdFs, &w.a.paths, &key, &scope, &replay).unwrap());
    assert_eq!(queued(&w, &key), 1, "the confirmed OID is queued again");
    Some((w, key))
}

fn queued(w: &World, key: &str) -> usize {
    let saved = store::binding_of(&StdFs, &w.a.paths, &w.account, key);
    saved.unwrap().unwrap().history.unwrap().replay.queue.len()
}

fn reopen_with_history(w: &World) -> Project {
    let (bound, project) = bind::open(&w.a.handle, &w.root_a);
    let mut project = project.unwrap();
    set_history(&mut project, &w.root_a.with_extension("history"));
    bind::drive(&w.a.handle, &project.shared(), &bound.unwrap());
    project
}

fn reopened_clears_the_queue(w: &World, key: &str) -> Project {
    w.a.gate.no_checkpoint_key.store(true, Ordering::SeqCst);
    let ops_from = w.a.ops().len();
    let project_a = reopen_with_history(w);
    settled_after_refresh(&w.a);
    let book = w.a.snapshot().book.expect("the reopened book drives");
    assert!(
        book.history_publication.unprovable_signing_key,
        "the reopened book has no signing key"
    );
    assert_eq!(book.history_publication.pending_uploads, 0);
    assert_eq!(
        queued(w, key),
        0,
        "the confirmed version left the saved queue"
    );
    let ops = w.a.ops()[ops_from..].to_vec();
    assert!(
        !ops.iter().any(|op| op.starts_with("History")),
        "no History request without the key: {ops:?}"
    );
    w.a.gate.no_checkpoint_key.store(false, Ordering::SeqCst);
    project_a
}

fn finish(w: World, project_a: Project) {
    w.a.slot.shutdown();
    w.b.slot.shutdown();
    project_a.close().unwrap();
    w.project_a.close().unwrap();
}

#[test]
fn a7_fix2_a_confirmed_version_leaves_the_queue_with_no_signing_key() {
    let Some((w, key)) = confirmed_and_requeued() else {
        return;
    };
    let project_a = reopened_clears_the_queue(&w, &key);
    finish(w, project_a);
}

#[test]
fn a8_c4_a_confirmed_version_leaves_the_queue_with_no_account_view() {
    let Some((mut w, key)) = confirmed_and_requeued() else {
        return;
    };
    w.a.slot.shutdown();
    let govs = w.a.slot.govs();
    govs.remove(&w.account);
    w.a.handle =
        w.a.slot
            .start(|| Some((w.a.make_start)()))
            .expect("the worker restarts");
    assert!(
        govs.view(&w.account).is_none(),
        "a fresh registry entry has no view"
    );
    let project_a = reopened_clears_the_queue(&w, &key);
    assert!(
        govs.view(&w.account).is_none(),
        "the confirmation cleared the queue before any account view arrived"
    );
    finish(w, project_a);
}

#[test]
fn issue3_a_landed_pub_id_head_acknowledges_and_clears_queue_without_signing_key() {
    let Some((mut w, key)) = confirmed_and_requeued() else {
        return;
    };
    let rpid = store::binding_of(&StdFs, &w.a.paths, &w.account, &key)
        .unwrap()
        .expect("book 1 is bound")
        .rpid;
    let vault_path = w.a.paths.vault(&w.account, &rpid).unwrap();
    let mut image: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&vault_path).unwrap()).unwrap();
    let history = image["historyRead"].as_object_mut().unwrap();
    history.remove("outbox");
    history.remove("published");
    std::fs::write(&vault_path, serde_json::to_vec(&image).unwrap()).unwrap();

    w.a.slot.shutdown();
    let govs = w.a.slot.govs();
    govs.remove(&w.account);
    w.a.handle =
        w.a.slot
            .start(|| Some((w.a.make_start)()))
            .expect("the worker restarts");
    let project_a = reopened_clears_the_queue(&w, &key);
    assert!(
        govs.view(&w.account).is_none(),
        "acknowledgment cleared the queue before any account view arrived"
    );
    let saved: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&vault_path).unwrap()).unwrap();
    assert!(
        saved["historyRead"]["published"]["oid"].is_string(),
        "durable confirmation recorded from own tip pub_id"
    );
    finish(w, project_a);
}

#[test]
fn a8_fix3_a_failed_supply_still_publishes_within_the_probe_after_the_clock_goes_back() {
    let Some(mut w) = world(false, "Book one", |project| {
        add_scene(project, "History scene", "Baseline.\n")
    }) else {
        return;
    };
    supply_account_view(&w);
    let project_a = std::mem::replace(
        &mut w.project_a,
        Project::create(&w.tmp.path().join("placeholder"), "Placeholder").unwrap(),
    );
    close(&w, project_a);
    let root = w.tmp.path().join("kitab-clock-a");
    let mut project = Project::create(&root, "Book two").unwrap();
    let scene = add_scene(&mut project, "Clock scene", "Synthetic baseline.\n");
    let history = root.with_extension("history");
    set_history(&mut project, &history);
    project.close().unwrap();
    let mut project = Project::open(&root).unwrap();
    set_history(&mut project, &history);
    enable(&w.a, &root, &project);
    tick_until(&[&w.a], &w.clock, "book 2's first round", || {
        let s = w.a.snapshot();
        settled(&s) && s.enable == SyncEnable::Idle
    });
    let rpid = store::binding_of(&StdFs, &w.a.paths, &w.account, &store::root_key(&root))
        .unwrap()
        .expect("book 2 is bound")
        .rpid;
    consent(&w, &project);
    edit_and_settle(&w, &mut project, &scene, "Archived line for the clock.\n");
    let shared = project.shared();
    let (gone, went) = mpsc::channel();
    *w.a.gate.on_history_create.lock().unwrap() = Some(Box::new(move || {
        let git_dir = shared.checkpoint_git_dir().expect("the History repository");
        let hidden = git_dir.with_extension("hidden");
        std::fs::rename(&git_dir, &hidden).unwrap();
        let _ = gone.send((git_dir, hidden));
    }));
    let creates = |w: &World| {
        w.a.ops()
            .iter()
            .filter(|op| **op == "HistoryBlobCreate")
            .count()
    };
    project.history_snapshot(Some("Clock step")).unwrap();
    let mut moved = None;
    tick_until(&[&w.a], &w.clock, "the first History create", || {
        moved = went.try_recv().ok();
        moved.is_some()
    });
    let (git_dir, hidden) = moved.unwrap();
    let created = creates(&w);
    assert!(
        tick_timers_until(&w.a, &w.clock, 6_000, || creates(&w) > created).is_none(),
        "a create went with the repository gone"
    );
    assert!(
        w.a.snapshot()
            .book
            .unwrap()
            .history_publication
            .pending_uploads
            > 0
    );
    w.clock.rewind(3 * 3_600_000);
    std::fs::rename(&hidden, &git_dir).unwrap();
    let head = |state: &kalem_sync_engine::state::SyncState| {
        state
            .history
            .heads
            .get(&state.device)
            .is_some_and(|head| head.archive_complete)
    };
    let took = tick_timers_until(&w.a, &w.clock, 60_000, || {
        head(&state_of(&w, &rpid))
            && w.a
                .snapshot()
                .book
                .is_some_and(|book| book.history_publication.pending_uploads == 0)
    });
    assert!(
        took.is_some(),
        "the version did not publish within the probe after the clock went back 3 h: {:?}",
        w.a.snapshot()
            .book
            .map(|book| book.history_publication.pending_uploads)
    );
    w.a.slot.shutdown();
    w.b.slot.shutdown();
    project.close().unwrap();
    w.project_a.close().unwrap();
}

#[test]
fn a8_fix6_a_confirmed_version_leaves_the_queue_during_continuous_live_work() {
    let Some((w, key)) = confirmed_and_requeued() else {
        return;
    };
    let mut offline = Project::open(&w.root_a).unwrap();
    write_scene(
        &mut offline,
        &w.scene,
        "An edit made while the book was closed.\n",
    );
    offline.close().unwrap();
    w.a.gate
        .file_budget_next_put
        .store(600_000, Ordering::SeqCst);
    let ops_from = w.a.ops().len();
    let project_a = reopen_with_history(&w);
    let held = |w: &World| w.a.gate.file_budget_next_put.load(Ordering::SeqCst) == 0;
    let took = tick_timers_until(&w.a, &w.clock, 120_000, || {
        held(&w) && queued(&w, &key) == 0
    });
    let book = w.a.snapshot().book.unwrap();
    assert!(
        took.is_some(),
        "the confirmed version stayed queued under live work: queued={} pending={} local_pending={}",
        queued(&w, &key),
        book.history_publication.pending_uploads,
        book.local_pending,
    );
    assert!(
        book.local_pending,
        "the live edit is still held when the queue clears"
    );
    assert_eq!(book.history_publication.pending_uploads, 0);
    let ops = w.a.ops()[ops_from..].to_vec();
    assert!(
        !ops.iter().any(|op| op.starts_with("History")),
        "no History request: {ops:?}"
    );
    let puts = ops.iter().filter(|op| **op == "Put").count();
    tick_timers_until(&w.a, &w.clock, 900_000, || {
        w.a.snapshot().book.is_some_and(|book| !book.local_pending)
    })
    .expect("the live edit lands once the hold ends");
    assert!(
        w.a.ops()[ops_from..]
            .iter()
            .filter(|op| **op == "Put")
            .count()
            > puts
    );
    finish(w, project_a);
}

#[test]
fn a8_fix2_c4_a_checkpoint_wake_lifts_a_failed_supply_and_edges_leave_it() {
    let Some(mut w) = world(false, "Book one", |project| {
        add_scene(project, "History scene", "Baseline.\n")
    }) else {
        return;
    };
    supply_account_view(&w);
    let project_a = std::mem::replace(
        &mut w.project_a,
        Project::create(&w.tmp.path().join("placeholder"), "Placeholder").unwrap(),
    );
    close(&w, project_a);
    let root = w.tmp.path().join("kitab-wake-a");
    let mut project = Project::create(&root, "Book two").unwrap();
    let scene = add_scene(&mut project, "Wake scene", "Synthetic baseline.\n");
    let history = root.with_extension("history");
    set_history(&mut project, &history);
    project.close().unwrap();
    let mut project = Project::open(&root).unwrap();
    set_history(&mut project, &history);
    enable(&w.a, &root, &project);
    tick_until(&[&w.a], &w.clock, "book 2's first round", || {
        let s = w.a.snapshot();
        settled(&s) && s.enable == SyncEnable::Idle
    });
    let rpid = store::binding_of(&StdFs, &w.a.paths, &w.account, &store::root_key(&root))
        .unwrap()
        .expect("book 2 is bound")
        .rpid;
    consent(&w, &project);
    edit_and_settle(&w, &mut project, &scene, "Archived line for the wake.\n");
    let git_dir = project
        .shared()
        .checkpoint_git_dir()
        .expect("the History repository");
    let hidden = w.tmp.path().join("unavailable-history");
    let shared = project.shared();
    let (gone, went) = mpsc::channel();
    *w.a.gate.on_history_create.lock().unwrap() = Some(Box::new(move || {
        let git_dir = shared.checkpoint_git_dir().expect("the History repository");
        let before = crate::sync::worker::supply_attempts(&git_dir);
        std::fs::rename(&git_dir, &hidden).unwrap();
        let _ = gone.send((git_dir, hidden, before));
    }));
    project.history_snapshot(Some("Wake step")).unwrap();
    let mut moved = None;
    tick_until(&[&w.a], &w.clock, "the first History create", || {
        moved = went.try_recv().ok();
        moved.is_some()
    });
    let (moved_dir, hidden, before) = moved.unwrap();
    let attempts = || crate::sync::worker::supply_attempts(&git_dir);
    let failed_at = w.clock.now().as_u64();
    tick_timers_until(&w.a, &w.clock, 4_000, || false);
    let failed = attempts();
    assert_eq!(
        failed,
        before + 1,
        "the next dependency's supply was tried once and failed, and not again at once"
    );
    let live_puts = || w.a.ops().into_iter().filter(|op| *op == "Put").count();
    let puts_before_edit = live_puts();
    write_scene(&mut project, &scene, "A live line inside the probe.\n");
    tick_timers_until(&w.a, &w.clock, 30_000, || {
        live_puts() > puts_before_edit
            && w.a.snapshot().book.is_some_and(|book| !book.local_pending)
    })
    .expect("the live edit is pushed");
    assert_eq!(
        live_puts(),
        puts_before_edit + 1,
        "only the scene edit is pushed while the History repository is away"
    );
    tick_timers_until(&w.a, &w.clock, 6_000, || false);
    assert!(
        w.clock.now().as_u64() - failed_at < 40_000,
        "the edge came inside the probe"
    );
    assert_eq!(
        attempts(),
        failed,
        "an ordinary edge opened a reader for the failed dependency again"
    );
    std::fs::rename(&hidden, &moved_dir).unwrap();
    let woke = w.clock.now().as_u64();
    project
        .history_snapshot(Some("A later checkpoint"))
        .unwrap();
    let took = tick_timers_until(&w.a, &w.clock, 10_000, || attempts() > failed);
    assert!(
        took.is_some(),
        "the checkpoint's wake did not lift the failed supply within 10 s"
    );
    assert!(
        w.clock.now().as_u64() - failed_at < 60_000,
        "lifted by the wake, before the probe would have"
    );
    let head = |state: &kalem_sync_engine::state::SyncState| {
        state
            .history
            .heads
            .get(&state.device)
            .is_some_and(|head| head.archive_complete)
    };
    tick_timers_until(&w.a, &w.clock, 40_000, || head(&state_of(&w, &rpid)))
        .expect("the version publishes once the failure is lifted");
    assert!(
        w.clock.now().as_u64() - woke < 60_000,
        "published inside the probe"
    );
    w.a.slot.shutdown();
    w.b.slot.shutdown();
    project.close().unwrap();
    w.project_a.close().unwrap();
}

#[test]
fn a8_fix2_c4_an_oversized_dependency_restage_is_progress_before_the_probe() {
    use crate::sync::worker::Feed;
    let Some(mut w) = world(false, "Book one", |project| {
        add_scene(project, "History scene", "Baseline.\n")
    }) else {
        return;
    };
    supply_account_view(&w);
    let project_a = std::mem::replace(
        &mut w.project_a,
        Project::create(&w.tmp.path().join("placeholder"), "Placeholder").unwrap(),
    );
    close(&w, project_a);
    let root = w.tmp.path().join("kitab-big-a");
    let mut project = Project::create(&root, "Book two").unwrap();
    let scene = add_scene(&mut project, "Big scene", "Synthetic baseline.\n");
    let history = root.with_extension("history");
    set_history(&mut project, &history);
    project.close().unwrap();
    let mut project = Project::open(&root).unwrap();
    set_history(&mut project, &history);
    enable(&w.a, &root, &project);
    tick_until(&[&w.a], &w.clock, "book 2's first round", || {
        let s = w.a.snapshot();
        settled(&s) && s.enable == SyncEnable::Idle
    });
    consent(&w, &project);
    let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
    let body: String = (0..12_000)
        .map(|_| {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            char::from(b'!' + u8::try_from((seed >> 33) % 94).unwrap())
        })
        .collect();
    edit_and_settle(&w, &mut project, &scene, &body);
    let gov = w.a.slot.govs().get_or(&w.account, || w.fx.gov.clone());
    let now = w.clock.now();
    let mut view = crate::sync::hosted::account(&w.fx.http, &gov, now, w.fx.token()).unwrap();
    view.limits.object_max = 6_000;
    let handle = w.a.handle.clone();
    let account = w.account.clone();
    let (lowered, heard) = mpsc::channel();
    *w.a.gate.on_history_create.lock().unwrap() = Some(Box::new(move || {
        handle.account_view(&account, &view);
        let _ = lowered.send(());
    }));
    let appends = |w: &World| {
        w.a.ops()
            .iter()
            .filter(|op| **op == "HistoryAppend")
            .count()
    };
    let before = appends(&w);
    let git_dir = project
        .shared()
        .checkpoint_git_dir()
        .expect("the History repository");
    let restages = crate::sync::worker::supply_restages(&git_dir);
    project.history_snapshot(Some("Too big")).unwrap();
    tick_until(&[&w.a], &w.clock, "the first History create", || {
        heard.try_recv().is_ok()
    });
    let took = tick_timers_until(&w.a, &w.clock, 40_000, || appends(&w) > before);
    assert!(
        took.is_some_and(|took| took < 30_000),
        "the restaged version's append waited for the probe: {took:?} ms"
    );
    assert!(
        crate::sync::worker::supply_restages(&git_dir) > restages,
        "the restage was returned as progress at the supply boundary"
    );
    w.a.slot.shutdown();
    w.b.slot.shutdown();
    project.close().unwrap();
    w.project_a.close().unwrap();
}
