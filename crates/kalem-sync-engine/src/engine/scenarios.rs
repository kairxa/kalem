use std::collections::BTreeMap;

use super::harness::{Ask, CrashHook, EffectKind, Harness, big_body, raw_body, scene};
use crate::engine::{AskId, Choice, Step};
use crate::model::Origin;

pub struct ScriptStep {
    pub label: &'static str,
    pub run: fn(&mut Harness),
}

pub struct Scenario {
    pub name: &'static str,
    pub hosted: bool,
    pub devices: usize,
    pub setup_devices: usize,
    pub first_sync: bool,
    pub steps: Vec<ScriptStep>,
    pub check: fn(&mut Harness, Option<(usize, usize)>),
    pub reask: Option<fn(&Ask) -> Choice>,
}

fn run(scenario: &Scenario) {
    run_point(scenario, None, "clean");
    for dev in 0..scenario.devices {
        for at in 0..scenario.steps.len() {
            let label = format!(
                "crash device {dev} after step {at} ({})",
                scenario.steps[at].label
            );
            run_point(scenario, Some((dev, at)), &label);
        }
    }
    run_stepcrash(scenario);
}

fn run_point(scenario: &Scenario, crash: Option<(usize, usize)>, label: &str) {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut h = Harness::new(scenario.hosted);
        for _ in 0..scenario.setup_devices {
            h.add_device(scenario.first_sync);
        }
        for (i, step) in scenario.steps.iter().enumerate() {
            (step.run)(&mut h);
            if let Some((dev, at)) = crash
                && at == i
                && dev < h.devices.len()
                && !h.saved[dev].0.is_empty()
            {
                h.crash(dev);
            }
        }
        quiesce(&mut h, scenario);
        (scenario.check)(&mut h, crash);
    }));
    if let Err(payload) = result {
        let msg = payload
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| payload.downcast_ref::<&str>().map(|s| s.to_string()))
            .unwrap_or_else(|| "unknown panic".to_owned());
        panic!("scenario {} [{label}] failed: {msg}", scenario.name);
    }
}

fn run_stepcrash(scenario: &Scenario) {
    let mut count = Harness::new(scenario.hosted);
    for _ in 0..scenario.setup_devices {
        count.add_device(scenario.first_sync);
    }
    for step in &scenario.steps {
        (step.run)(&mut count);
    }
    let mut points: Vec<(CrashHook, String)> = Vec::new();
    for (dev, kinds) in count.effect_kinds.iter().enumerate() {
        for (i, kind) in kinds.iter().enumerate() {
            let at = (i + 1) as u64;
            points.push((
                CrashHook::AfterEffect { dev, at },
                format!("stepcrash device {dev} after effect {at} ({kind:?})"),
            ));
            match kind {
                EffectKind::Put
                | EffectKind::Get
                | EffectKind::List
                | EffectKind::Upload
                | EffectKind::Range => {
                    points.push((
                        CrashHook::CommitWithoutFinish { dev, at },
                        format!(
                            "stepcrash device {dev} effect {at} ({kind:?}) commits without finish"
                        ),
                    ));
                }
                EffectKind::Apply { ops } if *ops > 1 => {
                    for keep in 1..*ops {
                        points.push((
                            CrashHook::ApplyPrefix { dev, at, keep },
                            format!(
                                "stepcrash device {dev} effect {at} (Apply) after {keep} of {ops} ops"
                            ),
                        ));
                    }
                }
                _ => {}
            }
        }
    }
    assert!(!points.is_empty(), "the script drives an effect");
    for (hook, label) in &points {
        run_steppoint(scenario, *hook, label);
    }
}

fn run_steppoint(scenario: &Scenario, hook: CrashHook, label: &str) {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut h = Harness::new(scenario.hosted);
        for _ in 0..scenario.setup_devices {
            h.add_device(scenario.first_sync);
        }
        h.crash_hook = Some(hook);
        for step in &scenario.steps {
            (step.run)(&mut h);
        }
        assert!(h.crash_hook.is_none(), "the hook fired");
        quiesce(&mut h, scenario);
        let dev = match hook {
            CrashHook::AfterEffect { dev, .. }
            | CrashHook::CommitWithoutFinish { dev, .. }
            | CrashHook::ApplyPrefix { dev, .. } => dev,
        };
        (scenario.check)(&mut h, Some((dev, 0)));
    }));
    if let Err(payload) = result {
        let msg = payload
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| payload.downcast_ref::<&str>().map(|s| s.to_string()))
            .unwrap_or_else(|| "unknown panic".to_owned());
        panic!("scenario {} [{label}] failed: {msg}", scenario.name);
    }
}

fn quiesce(h: &mut Harness, scenario: &Scenario) {
    let mut last = digest(h);
    for _ in 0..40 {
        for dev in 0..h.devices.len() {
            h.ping(dev);
        }
        h.advance(180_000);
        let mut asked = false;
        for (dev, ask) in h.drive_all() {
            asked = true;
            let reask = scenario.reask.expect("no ask survives the script");
            let id = match &ask {
                Ask::FirstSync { .. } => AskId::FirstSync,
                Ask::BulkDelete { .. } => AskId::BulkDelete,
                Ask::RemoteMissing { key } => AskId::RemoteMissing(key.clone()),
                Ask::OlderCopy { key, .. } => AskId::OlderCopy(key.clone()),
            };
            h.answer(dev, id, reask(&ask));
        }
        let now = digest(h);
        if now == last && !asked {
            return;
        }
        last = now;
    }
    panic!("scenario {} never rests", scenario.name);
}

type Digest = (BTreeMap<String, Vec<u8>>, Vec<BTreeMap<String, Vec<u8>>>);

fn digest(h: &mut Harness) -> Digest {
    let remote = h.remote_files();
    let mut locals = Vec::new();
    for dev in 0..h.devices.len() {
        locals.push(h.local_files(dev));
    }
    (remote, locals)
}

const A: usize = 0;
const B: usize = 1;

fn upload_scene(h: &mut Harness) {
    h.write(
        A,
        "manuscript/a.md",
        scene("s1scene1", "body"),
        Origin::Kalem,
    );
    h.settle();
}

fn sync(h: &mut Harness) {
    h.settle();
}

fn tell_b(h: &mut Harness) {
    h.ping(B);
    h.advance(1_200);
}

fn tell_a(h: &mut Harness) {
    h.ping(A);
    h.advance(1_200);
}

fn sc_lost_write_resends() -> Scenario {
    fn lose(h: &mut Harness) {
        h.remote.lose_replies(1);
    }
    fn edit(h: &mut Harness) {
        h.write(
            A,
            "manuscript/a.md",
            scene("s1scene1", "body plus"),
            Origin::Kalem,
        );
    }
    fn due(h: &mut Harness) {
        h.advance(10_000);
    }
    fn push(h: &mut Harness) {
        h.drive(A);
    }
    fn check(h: &mut Harness, _crash: Option<(usize, usize)>) {
        let want = scene("s1scene1", "body plus");
        assert_eq!(
            h.remote_files().get("manuscript/a.md").expect("the scene"),
            &want,
            "the retry lands"
        );
        assert_eq!(
            h.local_files(A).get("manuscript/a.md").expect("the scene"),
            &want,
            "both sides agree"
        );
        assert!(h.counts[A].puts >= 2, "the write went out");
    }
    Scenario {
        name: "lost_write_resends",
        hosted: true,
        devices: 1,
        setup_devices: 1,
        first_sync: true,
        steps: vec![
            ScriptStep {
                label: "upload",
                run: upload_scene,
            },
            ScriptStep {
                label: "lose",
                run: lose,
            },
            ScriptStep {
                label: "edit",
                run: edit,
            },
            ScriptStep {
                label: "due",
                run: due,
            },
            ScriptStep {
                label: "push",
                run: push,
            },
        ],
        check,
        reask: None,
    }
}

#[test]
fn lost_write_resends() {
    run(&sc_lost_write_resends());
}

fn sc_dropped_write_retries() -> Scenario {
    fn drop(h: &mut Harness) {
        h.remote.drop_requests(1);
    }
    fn edit(h: &mut Harness) {
        h.write(
            A,
            "manuscript/a.md",
            scene("s1scene1", "body plus"),
            Origin::Kalem,
        );
    }
    fn due(h: &mut Harness) {
        h.advance(10_000);
    }
    fn push(h: &mut Harness) {
        h.drive(A);
    }
    fn check(h: &mut Harness, crash: Option<(usize, usize)>) {
        let want = scene("s1scene1", "body plus");
        assert_eq!(
            h.remote_files().get("manuscript/a.md").expect("the scene"),
            &want,
            "the retry lands"
        );
        if crash.is_none() {
            assert_eq!(h.counts[A].puts, 3, "the drop costs one retry");
        } else {
            assert!(h.counts[A].puts >= 2, "the write went out");
        }
    }
    Scenario {
        name: "dropped_write_retries",
        hosted: true,
        devices: 1,
        setup_devices: 1,
        first_sync: true,
        steps: vec![
            ScriptStep {
                label: "upload",
                run: upload_scene,
            },
            ScriptStep {
                label: "drop",
                run: drop,
            },
            ScriptStep {
                label: "edit",
                run: edit,
            },
            ScriptStep {
                label: "due",
                run: due,
            },
            ScriptStep {
                label: "push",
                run: push,
            },
        ],
        check,
        reask: None,
    }
}

#[test]
fn dropped_write_retries() {
    run(&sc_dropped_write_retries());
}

fn sc_delayed_write_settles() -> Scenario {
    fn delay(h: &mut Harness) {
        h.remote.delay_write(2);
    }
    fn edit(h: &mut Harness) {
        h.write(
            A,
            "manuscript/a.md",
            scene("s1scene1", "body plus"),
            Origin::Kalem,
        );
    }
    fn due(h: &mut Harness) {
        h.advance(10_000);
    }
    fn push(h: &mut Harness) {
        h.drive(A);
    }
    fn check(h: &mut Harness, _crash: Option<(usize, usize)>) {
        let want = scene("s1scene1", "body plus");
        assert_eq!(
            h.remote_files().get("manuscript/a.md").expect("the scene"),
            &want,
            "the write settles"
        );
        assert_eq!(
            h.local_files(A).get("manuscript/a.md").expect("the scene"),
            &want,
            "both sides agree"
        );
    }
    Scenario {
        name: "delayed_write_settles",
        hosted: true,
        devices: 1,
        setup_devices: 1,
        first_sync: true,
        steps: vec![
            ScriptStep {
                label: "upload",
                run: upload_scene,
            },
            ScriptStep {
                label: "delay",
                run: delay,
            },
            ScriptStep {
                label: "edit",
                run: edit,
            },
            ScriptStep {
                label: "due",
                run: due,
            },
            ScriptStep {
                label: "push",
                run: push,
            },
        ],
        check,
        reask: None,
    }
}

#[test]
fn delayed_write_settles() {
    run(&sc_delayed_write_settles());
}

fn sc_lost_write_kept_ours() -> Scenario {
    fn lose(h: &mut Harness) {
        h.remote.lose_replies(1);
    }
    fn edit(h: &mut Harness) {
        h.write(
            A,
            "manuscript/a.md",
            scene("s1scene1", "body plus"),
            Origin::Kalem,
        );
    }
    fn due(h: &mut Harness) {
        h.advance(10_000);
    }
    fn push(h: &mut Harness) {
        h.drive(A);
    }
    fn past_backoff(h: &mut Harness) {
        h.advance(10_000);
    }
    fn retry(h: &mut Harness) {
        h.drive(A);
    }
    fn check(h: &mut Harness, crash: Option<(usize, usize)>) {
        let want = scene("s1scene1", "body plus");
        assert_eq!(
            h.remote_files().get("manuscript/a.md").expect("the scene"),
            &want,
            "the write lands"
        );
        assert_eq!(
            h.local_files(A).get("manuscript/a.md").expect("the scene"),
            &want,
            "both sides agree"
        );
        assert!(h.conflict_copies(A).is_empty(), "no copy on our own bytes");
        if crash.is_none() {
            assert_eq!(h.counts[A].puts, 3, "the retry adopts, and pushes no more");
        } else {
            assert!(h.counts[A].puts >= 2, "the write went out");
        }
    }
    Scenario {
        name: "lost_write_kept_ours",
        hosted: true,
        devices: 1,
        setup_devices: 1,
        first_sync: true,
        steps: vec![
            ScriptStep {
                label: "upload",
                run: upload_scene,
            },
            ScriptStep {
                label: "lose",
                run: lose,
            },
            ScriptStep {
                label: "edit",
                run: edit,
            },
            ScriptStep {
                label: "due",
                run: due,
            },
            ScriptStep {
                label: "push",
                run: push,
            },
            ScriptStep {
                label: "past_backoff",
                run: past_backoff,
            },
            ScriptStep {
                label: "retry",
                run: retry,
            },
        ],
        check,
        reask: None,
    }
}

#[test]
fn lost_write_kept_ours() {
    run(&sc_lost_write_kept_ours());
}

fn sc_rename_applied_crash() -> Scenario {
    fn rename(h: &mut Harness) {
        h.rename(A, "manuscript/a.md", "manuscript/z.md", Origin::Kalem);
    }
    fn due(h: &mut Harness) {
        h.advance(10_000);
    }
    fn check(h: &mut Harness, _crash: Option<(usize, usize)>) {
        let want = scene("s1scene1", "body");
        for (name, files) in [
            ("remote", h.remote_files()),
            ("a", h.local_files(A)),
            ("b", h.local_files(B)),
        ] {
            assert_eq!(
                files.get("manuscript/z.md").expect("the rename"),
                &want,
                "{name} agrees"
            );
            assert!(
                !files.contains_key("manuscript/a.md"),
                "{name} drops the old path"
            );
        }
    }
    Scenario {
        name: "rename_applied_crash",
        hosted: true,
        devices: 2,
        setup_devices: 2,
        first_sync: true,
        steps: vec![
            ScriptStep {
                label: "upload",
                run: upload_scene,
            },
            ScriptStep {
                label: "rename",
                run: rename,
            },
            ScriptStep {
                label: "due",
                run: due,
            },
            ScriptStep {
                label: "sync_a",
                run: sync,
            },
            ScriptStep {
                label: "tell_b",
                run: tell_b,
            },
            ScriptStep {
                label: "sync_b",
                run: sync,
            },
        ],
        check,
        reask: None,
    }
}

#[test]
fn rename_applied_crash() {
    run(&sc_rename_applied_crash());
}

fn sc_delete_for_good_crash() -> Scenario {
    fn upload_two(h: &mut Harness) {
        h.write(
            A,
            "manuscript/a.md",
            scene("s1scene1", "body"),
            Origin::Kalem,
        );
        h.write(
            A,
            "manuscript/b.md",
            scene("s1scene2", "body"),
            Origin::Kalem,
        );
        h.settle();
    }
    fn delete(h: &mut Harness) {
        h.delete(A, "manuscript/a.md", Origin::Kalem);
    }
    fn due(h: &mut Harness) {
        h.advance(10_000);
    }
    fn check(h: &mut Harness, _crash: Option<(usize, usize)>) {
        for (name, files) in [
            ("remote", h.remote_files()),
            ("a", h.local_files(A)),
            ("b", h.local_files(B)),
        ] {
            assert_eq!(files.len(), 1, "{name} holds one file");
            assert!(files.contains_key("manuscript/b.md"), "{name} keeps b");
        }
    }
    Scenario {
        name: "delete_for_good_crash",
        hosted: true,
        devices: 2,
        setup_devices: 2,
        first_sync: true,
        steps: vec![
            ScriptStep {
                label: "upload",
                run: upload_two,
            },
            ScriptStep {
                label: "delete",
                run: delete,
            },
            ScriptStep {
                label: "due",
                run: due,
            },
            ScriptStep {
                label: "sync_a",
                run: sync,
            },
            ScriptStep {
                label: "tell_b",
                run: tell_b,
            },
            ScriptStep {
                label: "sync_b",
                run: sync,
            },
        ],
        check,
        reask: None,
    }
}

#[test]
fn delete_for_good_crash() {
    run(&sc_delete_for_good_crash());
}

fn sc_edit_applied_crash_edit_on_top() -> Scenario {
    fn edit2(h: &mut Harness) {
        h.write(A, "manuscript/a.md", scene("s1scene1", "v2"), Origin::Kalem);
    }
    fn due(h: &mut Harness) {
        h.advance(10_000);
    }
    fn edit3(h: &mut Harness) {
        h.write(A, "manuscript/a.md", scene("s1scene1", "v3"), Origin::Kalem);
    }
    fn check(h: &mut Harness, _crash: Option<(usize, usize)>) {
        let want = scene("s1scene1", "v3");
        for (name, files) in [
            ("remote", h.remote_files()),
            ("a", h.local_files(A)),
            ("b", h.local_files(B)),
        ] {
            assert_eq!(
                files.get("manuscript/a.md").expect("the scene"),
                &want,
                "{name} converges"
            );
        }
    }
    Scenario {
        name: "edit_applied_crash_edit_on_top",
        hosted: true,
        devices: 2,
        setup_devices: 2,
        first_sync: true,
        steps: vec![
            ScriptStep {
                label: "upload",
                run: upload_scene,
            },
            ScriptStep {
                label: "edit2",
                run: edit2,
            },
            ScriptStep {
                label: "due",
                run: due,
            },
            ScriptStep {
                label: "sync_a",
                run: sync,
            },
            ScriptStep {
                label: "tell_b",
                run: tell_b,
            },
            ScriptStep {
                label: "sync_b",
                run: sync,
            },
            ScriptStep {
                label: "edit3",
                run: edit3,
            },
            ScriptStep {
                label: "due3",
                run: due,
            },
            ScriptStep {
                label: "sync_a3",
                run: sync,
            },
            ScriptStep {
                label: "tell_b3",
                run: tell_b,
            },
            ScriptStep {
                label: "sync_b3",
                run: sync,
            },
        ],
        check,
        reask: None,
    }
}

#[test]
fn edit_applied_crash_edit_on_top() {
    run(&sc_edit_applied_crash_edit_on_top());
}

fn drive_until(
    h: &mut Harness,
    dev: usize,
    label: &str,
    mut cond: impl FnMut(&mut Harness) -> bool,
) {
    for _ in 0..6 {
        h.drive(dev);
        if cond(h) {
            return;
        }
    }
    panic!("{label}");
}

fn sc_edit_beats_tomb_crash() -> Scenario {
    fn tomb_a(h: &mut Harness) {
        h.delete(A, "manuscript/a.md", Origin::Kalem);
        h.advance(10_000);
        drive_until(h, A, "the tomb lands", |h| {
            !h.remote_files().contains_key("manuscript/a.md")
        });
    }
    fn edit_b(h: &mut Harness) {
        h.write(
            B,
            "manuscript/a.md",
            scene("s1scene1", "b edit"),
            Origin::Kalem,
        );
    }
    fn due(h: &mut Harness) {
        h.advance(10_000);
    }
    fn push_b(h: &mut Harness) {
        let want = scene("s1scene1", "b edit");
        drive_until(h, B, "the edit lands over the tomb", |h| {
            h.remote_files().get("manuscript/a.md") == Some(&want)
        });
    }
    fn check(h: &mut Harness, _crash: Option<(usize, usize)>) {
        let want = scene("s1scene1", "b edit");
        for (name, files) in [
            ("remote", h.remote_files()),
            ("a", h.local_files(A)),
            ("b", h.local_files(B)),
        ] {
            assert_eq!(
                files.get("manuscript/a.md").expect("the edit"),
                &want,
                "{name} keeps the edit"
            );
        }
        assert!(
            h.conflict_copies(A).is_empty() && h.conflict_copies(B).is_empty(),
            "no copy on a beaten tomb"
        );
    }
    Scenario {
        name: "edit_beats_tomb_crash",
        hosted: true,
        devices: 2,
        setup_devices: 2,
        first_sync: true,
        steps: vec![
            ScriptStep {
                label: "upload",
                run: upload_scene,
            },
            ScriptStep {
                label: "tomb_a",
                run: tomb_a,
            },
            ScriptStep {
                label: "edit_b",
                run: edit_b,
            },
            ScriptStep {
                label: "due",
                run: due,
            },
            ScriptStep {
                label: "push_b",
                run: push_b,
            },
            ScriptStep {
                label: "tell_a",
                run: tell_a,
            },
            ScriptStep {
                label: "sync",
                run: sync,
            },
        ],
        check,
        reask: None,
    }
}

#[test]
fn edit_beats_tomb_crash() {
    run(&sc_edit_beats_tomb_crash());
}

fn sc_vanish_412_writes_theirs_crash() -> Scenario {
    fn edit_b(h: &mut Harness) {
        h.write(
            B,
            "manuscript/a.md",
            scene("s1scene1", "b edit"),
            Origin::Kalem,
        );
    }
    fn due(h: &mut Harness) {
        h.advance(10_000);
    }
    fn push_b(h: &mut Harness) {
        let want = scene("s1scene1", "b edit");
        drive_until(h, B, "the edit lands", |h| {
            h.remote_files().get("manuscript/a.md") == Some(&want)
        });
    }
    fn vanish_a(h: &mut Harness) {
        h.delete(A, "manuscript/a.md", Origin::Kalem);
        h.advance(10_000);
        let want = scene("s1scene1", "b edit");
        drive_until(h, A, "the vanish writes theirs", |h| {
            h.local_files(A).get("manuscript/a.md") == Some(&want)
        });
    }
    fn check(h: &mut Harness, _crash: Option<(usize, usize)>) {
        let want = scene("s1scene1", "b edit");
        for (name, files) in [
            ("remote", h.remote_files()),
            ("a", h.local_files(A)),
            ("b", h.local_files(B)),
        ] {
            assert_eq!(
                files.get("manuscript/a.md").expect("the edit"),
                &want,
                "{name} keeps the edit"
            );
        }
        assert!(
            h.conflict_copies(A).is_empty() && h.conflict_copies(B).is_empty(),
            "no copy on a beaten vanish"
        );
    }
    Scenario {
        name: "vanish_412_writes_theirs_crash",
        hosted: true,
        devices: 2,
        setup_devices: 2,
        first_sync: true,
        steps: vec![
            ScriptStep {
                label: "upload",
                run: upload_scene,
            },
            ScriptStep {
                label: "edit_b",
                run: edit_b,
            },
            ScriptStep {
                label: "due",
                run: due,
            },
            ScriptStep {
                label: "push_b",
                run: push_b,
            },
            ScriptStep {
                label: "vanish_a",
                run: vanish_a,
            },
            ScriptStep {
                label: "tell_b",
                run: tell_b,
            },
            ScriptStep {
                label: "sync",
                run: sync,
            },
        ],
        check,
        reask: None,
    }
}

#[test]
fn vanish_412_writes_theirs_crash() {
    run(&sc_vanish_412_writes_theirs_crash());
}

fn join_late(h: &mut Harness) {
    assert_eq!(h.add_device(true), B, "b joins second");
}

fn diverge_b(h: &mut Harness) {
    h.write(
        B,
        "manuscript/a.md",
        scene("s1scene1", "local body"),
        Origin::Kalem,
    );
}

fn ask_first_sync(h: &mut Harness) {
    h.ping(B);
    h.advance(1_200);
    let mut asks = h.drive_all();
    if asks.is_empty() && h.crashed {
        asks = h.drive_all();
    }
    assert_eq!(asks.len(), 1, "one ask");
    match &asks[0] {
        (dev, Ask::FirstSync { n }) => {
            assert_eq!(*dev, B, "the joiner asks");
            assert_eq!(*n, 1, "one differing file");
        }
        _ => panic!("a first-sync ask, not {:?}", asks[0].1),
    }
}

fn answer_keep_both(h: &mut Harness) {
    h.answer(B, AskId::FirstSync, Choice::KeepBoth);
}

fn answer_use_this(h: &mut Harness) {
    h.answer(B, AskId::FirstSync, Choice::UseThis);
}

fn answer_use_synced(h: &mut Harness) {
    h.answer(B, AskId::FirstSync, Choice::UseSynced);
}

fn apply_keep_both(h: &mut Harness) {
    h.settle_answering(keep_both_again);
}

fn apply_use_this(h: &mut Harness) {
    h.settle_answering(use_this_again);
}

fn apply_use_synced(h: &mut Harness) {
    h.settle_answering(use_synced_again);
}

fn keep_both_again(_ask: &Ask) -> Choice {
    Choice::KeepBoth
}

fn use_this_again(_ask: &Ask) -> Choice {
    Choice::UseThis
}

fn use_synced_again(_ask: &Ask) -> Choice {
    Choice::UseSynced
}

fn sc_first_sync_keep_both_crash() -> Scenario {
    fn check(h: &mut Harness, _crash: Option<(usize, usize)>) {
        let theirs = scene("s1scene1", "body");
        let ours = scene("s1scene1", "local body");
        assert_eq!(
            h.local_files(B).get("manuscript/a.md").expect("the file"),
            &theirs,
            "theirs stays live"
        );
        assert_eq!(h.conflict_copies(B), vec![ours], "ours is kept once");
        assert!(matches!(h.drive(B), Step::Wait(_)), "no ask at rest");
    }
    Scenario {
        name: "first_sync_keep_both_crash",
        hosted: true,
        devices: 2,
        setup_devices: 1,
        first_sync: true,
        steps: vec![
            ScriptStep {
                label: "upload",
                run: upload_scene,
            },
            ScriptStep {
                label: "join",
                run: join_late,
            },
            ScriptStep {
                label: "diverge",
                run: diverge_b,
            },
            ScriptStep {
                label: "ask",
                run: ask_first_sync,
            },
            ScriptStep {
                label: "answer",
                run: answer_keep_both,
            },
            ScriptStep {
                label: "apply",
                run: apply_keep_both,
            },
        ],
        check,
        reask: Some(keep_both_again),
    }
}

#[test]
fn first_sync_keep_both_crash() {
    run(&sc_first_sync_keep_both_crash());
}

fn sc_first_sync_use_this_crash() -> Scenario {
    fn check(h: &mut Harness, _crash: Option<(usize, usize)>) {
        let ours = scene("s1scene1", "local body");
        assert_eq!(
            h.remote_files().get("manuscript/a.md").expect("the file"),
            &ours,
            "ours wins the vault"
        );
        assert_eq!(
            h.local_files(B).get("manuscript/a.md").expect("the file"),
            &ours,
            "ours stays put"
        );
        assert!(matches!(h.drive(B), Step::Wait(_)), "no ask at rest");
    }
    Scenario {
        name: "first_sync_use_this_crash",
        hosted: true,
        devices: 2,
        setup_devices: 1,
        first_sync: true,
        steps: vec![
            ScriptStep {
                label: "upload",
                run: upload_scene,
            },
            ScriptStep {
                label: "join",
                run: join_late,
            },
            ScriptStep {
                label: "diverge",
                run: diverge_b,
            },
            ScriptStep {
                label: "ask",
                run: ask_first_sync,
            },
            ScriptStep {
                label: "answer",
                run: answer_use_this,
            },
            ScriptStep {
                label: "push",
                run: apply_use_this,
            },
        ],
        check,
        reask: Some(use_this_again),
    }
}

#[test]
fn first_sync_use_this_crash() {
    run(&sc_first_sync_use_this_crash());
}

fn sc_first_sync_use_synced_crash() -> Scenario {
    fn check(h: &mut Harness, _crash: Option<(usize, usize)>) {
        let theirs = scene("s1scene1", "body");
        assert_eq!(
            h.local_files(B).get("manuscript/a.md").expect("the file"),
            &theirs,
            "theirs stays live"
        );
        assert!(h.conflict_copies(B).is_empty(), "no copy is kept");
        assert!(matches!(h.drive(B), Step::Wait(_)), "no ask at rest");
    }
    Scenario {
        name: "first_sync_use_synced_crash",
        hosted: true,
        devices: 2,
        setup_devices: 1,
        first_sync: true,
        steps: vec![
            ScriptStep {
                label: "upload",
                run: upload_scene,
            },
            ScriptStep {
                label: "join",
                run: join_late,
            },
            ScriptStep {
                label: "diverge",
                run: diverge_b,
            },
            ScriptStep {
                label: "ask",
                run: ask_first_sync,
            },
            ScriptStep {
                label: "answer",
                run: answer_use_synced,
            },
            ScriptStep {
                label: "apply",
                run: apply_use_synced,
            },
        ],
        check,
        reask: Some(use_synced_again),
    }
}

#[test]
fn first_sync_use_synced_crash() {
    run(&sc_first_sync_use_synced_crash());
}

fn upload_capital(h: &mut Harness) {
    h.write(
        A,
        "manuscript/A.md",
        scene("s1pairthes", "synced body"),
        Origin::Kalem,
    );
    h.settle();
}

fn pair_diverge(h: &mut Harness) {
    h.write(
        B,
        "manuscript/a.md",
        scene("s1pairours", "local body"),
        Origin::Kalem,
    );
}

fn sc_first_sync_pair_keep_both_crash() -> Scenario {
    fn check(h: &mut Harness, _crash: Option<(usize, usize)>) {
        let ours = scene("s1pairours", "local body");
        let theirs = scene("s1pairthes", "synced body");
        for (name, files) in [
            ("remote", h.remote_files()),
            ("a", h.local_files(A)),
            ("b", h.local_files(B)),
        ] {
            assert_eq!(files.len(), 2, "{name} holds both sides");
            let mut bodies: Vec<Vec<u8>> = files.values().cloned().collect();
            bodies.sort();
            let mut want = vec![ours.clone(), theirs.clone()];
            want.sort();
            assert_eq!(bodies, want, "{name} keeps both bytes");
        }
        assert!(
            h.conflict_copies(A).is_empty() && h.conflict_copies(B).is_empty(),
            "no copy on a pair"
        );
        assert!(matches!(h.drive(B), Step::Wait(_)), "no ask at rest");
    }
    Scenario {
        name: "first_sync_pair_keep_both_crash",
        hosted: true,
        devices: 2,
        setup_devices: 1,
        first_sync: true,
        steps: vec![
            ScriptStep {
                label: "upload",
                run: upload_capital,
            },
            ScriptStep {
                label: "join",
                run: join_late,
            },
            ScriptStep {
                label: "diverge",
                run: pair_diverge,
            },
            ScriptStep {
                label: "ask",
                run: ask_first_sync,
            },
            ScriptStep {
                label: "answer",
                run: answer_keep_both,
            },
            ScriptStep {
                label: "apply",
                run: apply_keep_both,
            },
        ],
        check,
        reask: Some(keep_both_again),
    }
}

#[test]
fn first_sync_pair_keep_both_crash() {
    run(&sc_first_sync_pair_keep_both_crash());
}

fn sc_first_sync_pair_use_this_crash() -> Scenario {
    fn check(h: &mut Harness, _crash: Option<(usize, usize)>) {
        let ours = scene("s1pairours", "local body");
        for (name, files) in [
            ("remote", h.remote_files()),
            ("a", h.local_files(A)),
            ("b", h.local_files(B)),
        ] {
            assert_eq!(files.len(), 1, "{name} holds one file");
            assert_eq!(
                files.get("manuscript/a.md").expect("the file"),
                &ours,
                "{name} keeps ours"
            );
        }
        assert!(
            h.conflict_copies(A).is_empty() && h.conflict_copies(B).is_empty(),
            "no copy on a pair"
        );
        assert!(matches!(h.drive(B), Step::Wait(_)), "no ask at rest");
    }
    Scenario {
        name: "first_sync_pair_use_this_crash",
        hosted: true,
        devices: 2,
        setup_devices: 1,
        first_sync: true,
        steps: vec![
            ScriptStep {
                label: "upload",
                run: upload_capital,
            },
            ScriptStep {
                label: "join",
                run: join_late,
            },
            ScriptStep {
                label: "diverge",
                run: pair_diverge,
            },
            ScriptStep {
                label: "ask",
                run: ask_first_sync,
            },
            ScriptStep {
                label: "answer",
                run: answer_use_this,
            },
            ScriptStep {
                label: "push",
                run: apply_use_this,
            },
        ],
        check,
        reask: Some(use_this_again),
    }
}

#[test]
fn first_sync_pair_use_this_crash() {
    run(&sc_first_sync_pair_use_this_crash());
}

fn sc_first_sync_pair_use_synced_crash() -> Scenario {
    fn check(h: &mut Harness, _crash: Option<(usize, usize)>) {
        let theirs = scene("s1pairthes", "synced body");
        for (name, files) in [
            ("remote", h.remote_files()),
            ("a", h.local_files(A)),
            ("b", h.local_files(B)),
        ] {
            assert_eq!(files.len(), 1, "{name} holds one file");
            assert_eq!(
                files.get("manuscript/A.md").expect("the file"),
                &theirs,
                "{name} keeps theirs at the vault's path"
            );
        }
        assert!(
            h.conflict_copies(A).is_empty() && h.conflict_copies(B).is_empty(),
            "no copy on a pair"
        );
        assert!(matches!(h.drive(B), Step::Wait(_)), "no ask at rest");
    }
    Scenario {
        name: "first_sync_pair_use_synced_crash",
        hosted: true,
        devices: 2,
        setup_devices: 1,
        first_sync: true,
        steps: vec![
            ScriptStep {
                label: "upload",
                run: upload_capital,
            },
            ScriptStep {
                label: "join",
                run: join_late,
            },
            ScriptStep {
                label: "diverge",
                run: pair_diverge,
            },
            ScriptStep {
                label: "ask",
                run: ask_first_sync,
            },
            ScriptStep {
                label: "answer",
                run: answer_use_synced,
            },
            ScriptStep {
                label: "apply",
                run: apply_use_synced,
            },
        ],
        check,
        reask: Some(use_synced_again),
    }
}

#[test]
fn first_sync_pair_use_synced_crash() {
    run(&sc_first_sync_pair_use_synced_crash());
}

fn tomb_scene(h: &mut Harness) {
    h.delete(A, "manuscript/a.md", Origin::Kalem);
    h.advance(10_000);
    h.settle();
}

fn sc_first_sync_tombstoned_keep_both_crash() -> Scenario {
    fn check(h: &mut Harness, _crash: Option<(usize, usize)>) {
        let ours = scene("s1scene1", "local body");
        assert!(h.remote_files().is_empty(), "the tomb stands");
        assert!(h.local_files(A).is_empty(), "a stays empty");
        assert!(
            !h.local_files(B).contains_key("manuscript/a.md"),
            "b removes its copy"
        );
        assert_eq!(h.conflict_copies(B), vec![ours], "ours is kept once");
        assert!(matches!(h.drive(B), Step::Wait(_)), "no ask at rest");
    }
    Scenario {
        name: "first_sync_tombstoned_keep_both_crash",
        hosted: true,
        devices: 2,
        setup_devices: 1,
        first_sync: true,
        steps: vec![
            ScriptStep {
                label: "upload",
                run: upload_scene,
            },
            ScriptStep {
                label: "tomb",
                run: tomb_scene,
            },
            ScriptStep {
                label: "join",
                run: join_late,
            },
            ScriptStep {
                label: "diverge",
                run: diverge_b,
            },
            ScriptStep {
                label: "ask",
                run: ask_first_sync,
            },
            ScriptStep {
                label: "answer",
                run: answer_keep_both,
            },
            ScriptStep {
                label: "apply",
                run: apply_keep_both,
            },
        ],
        check,
        reask: Some(keep_both_again),
    }
}

#[test]
fn first_sync_tombstoned_keep_both_crash() {
    run(&sc_first_sync_tombstoned_keep_both_crash());
}

fn sc_first_sync_tombstoned_use_synced_crash() -> Scenario {
    fn check(h: &mut Harness, _crash: Option<(usize, usize)>) {
        assert!(h.remote_files().is_empty(), "the tomb stands");
        assert!(h.local_files(A).is_empty(), "a stays empty");
        assert!(h.local_files(B).is_empty(), "b stays empty");
        assert!(h.conflict_copies(B).is_empty(), "no copy is kept");
        assert!(matches!(h.drive(B), Step::Wait(_)), "no ask at rest");
    }
    Scenario {
        name: "first_sync_tombstoned_use_synced_crash",
        hosted: true,
        devices: 2,
        setup_devices: 1,
        first_sync: true,
        steps: vec![
            ScriptStep {
                label: "upload",
                run: upload_scene,
            },
            ScriptStep {
                label: "tomb",
                run: tomb_scene,
            },
            ScriptStep {
                label: "join",
                run: join_late,
            },
            ScriptStep {
                label: "diverge",
                run: diverge_b,
            },
            ScriptStep {
                label: "ask",
                run: ask_first_sync,
            },
            ScriptStep {
                label: "answer",
                run: answer_use_synced,
            },
            ScriptStep {
                label: "apply",
                run: apply_use_synced,
            },
        ],
        check,
        reask: Some(use_synced_again),
    }
}

#[test]
fn first_sync_tombstoned_use_synced_crash() {
    run(&sc_first_sync_tombstoned_use_synced_crash());
}

fn sc_first_sync_tombstoned_use_this_crash() -> Scenario {
    fn check(h: &mut Harness, _crash: Option<(usize, usize)>) {
        let ours = scene("s1scene1", "local body");
        for (name, files) in [
            ("remote", h.remote_files()),
            ("a", h.local_files(A)),
            ("b", h.local_files(B)),
        ] {
            assert_eq!(
                files.get("manuscript/a.md").expect("the file"),
                &ours,
                "{name} keeps ours"
            );
        }
        assert!(h.conflict_copies(B).is_empty(), "no copy is kept");
        assert!(matches!(h.drive(B), Step::Wait(_)), "no ask at rest");
    }
    Scenario {
        name: "first_sync_tombstoned_use_this_crash",
        hosted: true,
        devices: 2,
        setup_devices: 1,
        first_sync: true,
        steps: vec![
            ScriptStep {
                label: "upload",
                run: upload_scene,
            },
            ScriptStep {
                label: "tomb",
                run: tomb_scene,
            },
            ScriptStep {
                label: "join",
                run: join_late,
            },
            ScriptStep {
                label: "diverge",
                run: diverge_b,
            },
            ScriptStep {
                label: "ask",
                run: ask_first_sync,
            },
            ScriptStep {
                label: "answer",
                run: answer_use_this,
            },
            ScriptStep {
                label: "push",
                run: apply_use_this,
            },
        ],
        check,
        reask: Some(use_this_again),
    }
}

#[test]
fn first_sync_tombstoned_use_this_crash() {
    run(&sc_first_sync_tombstoned_use_this_crash());
}

fn tomb_a_lands(h: &mut Harness) {
    h.delete(A, "manuscript/a.md", Origin::Kalem);
    h.advance(10_000);
    drive_until(h, A, "the tomb lands", |h| {
        !h.remote_files().contains_key("manuscript/a.md")
    });
}

fn lose_b(h: &mut Harness) {
    h.lose_state(B);
}

fn sc_lose_state_after_delete_keep_both_crash() -> Scenario {
    fn check(h: &mut Harness, _crash: Option<(usize, usize)>) {
        let ours = scene("s1scene1", "body");
        assert!(h.remote_files().is_empty(), "the tomb stands");
        assert!(h.local_files(A).is_empty(), "a stays empty");
        assert!(
            !h.local_files(B).contains_key("manuscript/a.md"),
            "b removes its copy"
        );
        assert_eq!(h.conflict_copies(B), vec![ours], "ours is kept once");
        assert!(matches!(h.drive(B), Step::Wait(_)), "no ask at rest");
    }
    Scenario {
        name: "lose_state_after_delete_keep_both_crash",
        hosted: true,
        devices: 2,
        setup_devices: 2,
        first_sync: true,
        steps: vec![
            ScriptStep {
                label: "upload",
                run: upload_scene,
            },
            ScriptStep {
                label: "tomb",
                run: tomb_a_lands,
            },
            ScriptStep {
                label: "lose",
                run: lose_b,
            },
            ScriptStep {
                label: "ask",
                run: ask_first_sync,
            },
            ScriptStep {
                label: "answer",
                run: answer_keep_both,
            },
            ScriptStep {
                label: "apply",
                run: apply_keep_both,
            },
        ],
        check,
        reask: Some(keep_both_again),
    }
}

#[test]
fn lose_state_after_delete_keep_both_crash() {
    run(&sc_lose_state_after_delete_keep_both_crash());
}

fn sc_park_413_crash() -> Scenario {
    fn cap(h: &mut Harness) {
        h.object_max(A, Some(400));
    }
    fn upload_big(h: &mut Harness) {
        h.write(
            A,
            "manuscript/a.md",
            big_body(0, "s1scene1", 500),
            Origin::Kalem,
        );
        h.settle();
    }
    fn edit_big(h: &mut Harness) {
        h.advance(31_000);
        h.write(
            A,
            "manuscript/a.md",
            big_body(1, "s1scene1", 500),
            Origin::Kalem,
        );
        h.drive(A);
    }
    fn uncap(h: &mut Harness) {
        h.object_max(A, None);
    }
    fn shrink(h: &mut Harness) {
        h.advance(31_000);
        h.write(
            A,
            "manuscript/a.md",
            scene("s1scene1", "tiny"),
            Origin::Kalem,
        );
        h.settle();
    }
    fn check(h: &mut Harness, crash: Option<(usize, usize)>) {
        assert_eq!(h.counts[A].uploads, 0, "no upload on the objectMax path");
        match crash {
            None => assert_eq!(h.counts[A].puts, 1, "one try under the max"),
            Some(_) => assert!(
                h.counts[A].puts <= 2,
                "at most one re-send per crash, got {}",
                h.counts[A].puts
            ),
        }
        assert_eq!(
            h.remote_files().get("manuscript/a.md").expect("the scene"),
            &scene("s1scene1", "tiny"),
            "the fitting edit lands"
        );
        assert!(h.saved_state(A).parked.is_empty(), "the park releases");
    }
    Scenario {
        name: "park_413_crash",
        hosted: true,
        devices: 1,
        setup_devices: 1,
        first_sync: true,
        steps: vec![
            ScriptStep {
                label: "cap",
                run: cap,
            },
            ScriptStep {
                label: "upload_big",
                run: upload_big,
            },
            ScriptStep {
                label: "edit_big",
                run: edit_big,
            },
            ScriptStep {
                label: "uncap",
                run: uncap,
            },
            ScriptStep {
                label: "shrink",
                run: shrink,
            },
        ],
        check,
        reask: None,
    }
}

#[test]
fn park_413_crash() {
    run(&sc_park_413_crash());
}

fn sc_park_413_refused_crash() -> Scenario {
    fn cap(h: &mut Harness) {
        h.remote.set_object_max(Some(400));
    }
    fn upload_big(h: &mut Harness) {
        h.write(
            A,
            "manuscript/a.md",
            big_body(0, "s1scene1", 500),
            Origin::Kalem,
        );
        h.settle();
    }
    fn edit_big(h: &mut Harness) {
        h.advance(31_000);
        h.write(
            A,
            "manuscript/a.md",
            big_body(1, "s1scene1", 500),
            Origin::Kalem,
        );
        h.drive(A);
    }
    fn uncap(h: &mut Harness) {
        h.remote.set_object_max(None);
    }
    fn shrink(h: &mut Harness) {
        h.advance(31_000);
        h.write(
            A,
            "manuscript/a.md",
            scene("s1scene1", "tiny"),
            Origin::Kalem,
        );
        h.settle();
    }
    fn check(h: &mut Harness, crash: Option<(usize, usize)>) {
        assert_eq!(h.counts[A].uploads, 0, "no upload: the seal fits one PUT");
        match crash {
            None => assert_eq!(h.counts[A].puts, 2, "one refusal, one try"),
            Some(_) => assert!(
                h.counts[A].puts <= 3,
                "at most one re-send per crash, got {}",
                h.counts[A].puts
            ),
        }
        assert_eq!(
            h.remote_files().get("manuscript/a.md").expect("the scene"),
            &scene("s1scene1", "tiny"),
            "the fitting edit lands"
        );
        assert!(h.saved_state(A).parked.is_empty(), "the park releases");
    }
    Scenario {
        name: "park_413_refused_crash",
        hosted: true,
        devices: 1,
        setup_devices: 1,
        first_sync: true,
        steps: vec![
            ScriptStep {
                label: "cap",
                run: cap,
            },
            ScriptStep {
                label: "upload_big",
                run: upload_big,
            },
            ScriptStep {
                label: "edit_big",
                run: edit_big,
            },
            ScriptStep {
                label: "uncap",
                run: uncap,
            },
            ScriptStep {
                label: "shrink",
                run: shrink,
            },
        ],
        check,
        reask: None,
    }
}

#[test]
fn park_413_refused_crash() {
    run(&sc_park_413_refused_crash());
}

fn sc_two_files_one_bid_crash() -> Scenario {
    fn cap(h: &mut Harness) {
        h.object_max(A, Some(400));
    }
    fn pair(h: &mut Harness) {
        let body = raw_body(7, 1_000_001);
        h.write(A, "manuscript/a.md", body.clone(), Origin::Other);
        h.write(A, "manuscript/b.md", body, Origin::Other);
        h.lock(A, "manuscript/a.md");
        h.lock(A, "manuscript/b.md");
        h.settle();
    }
    fn release(h: &mut Harness) {
        assert!(!h.saved_state(A).parked.is_empty(), "parked");
        h.object_max(A, Some(2_000_000));
        h.advance(31_000);
        h.settle();
    }
    fn check(h: &mut Harness, _crash: Option<(usize, usize)>) {
        assert!(h.counts[A].puts >= 3, "the blob and its pointers go");
        assert_eq!(h.remote_files().len(), 2, "both files land");
        assert!(h.saved_state(A).parked.is_empty(), "the park releases");
        assert_eq!(h.counts[A].uploads, 0, "no upload on the objectMax path");
        assert_eq!(
            h.refused_blob_puts[A], 0,
            "no refused blob PUT, got {}",
            h.refused_blob_puts[A]
        );
    }
    Scenario {
        name: "two_files_one_bid_crash",
        hosted: true,
        devices: 1,
        setup_devices: 1,
        first_sync: true,
        steps: vec![
            ScriptStep {
                label: "cap",
                run: cap,
            },
            ScriptStep {
                label: "pair",
                run: pair,
            },
            ScriptStep {
                label: "release",
                run: release,
            },
        ],
        check,
        reask: None,
    }
}

#[test]
fn two_files_one_bid_crash() {
    run(&sc_two_files_one_bid_crash());
}

fn sc_upload_round_trip_crash() -> Scenario {
    fn cap(h: &mut Harness) {
        h.remote.set_single_put_max(400);
        h.remote.set_part_size(100);
        h.add_device(true);
    }
    fn upload(h: &mut Harness) {
        h.write(
            A,
            "manuscript/a.md",
            big_body(0, "s1scene1", 500),
            Origin::Kalem,
        );
        h.settle();
    }
    fn join(h: &mut Harness) {
        h.add_device(true);
        h.settle();
    }
    fn check(h: &mut Harness, crash: Option<(usize, usize)>) {
        let want = big_body(0, "s1scene1", 500);
        assert_eq!(
            h.remote_files().get("manuscript/a.md").expect("the scene"),
            &want,
            "the upload lands"
        );
        assert_eq!(
            h.local_files(B).get("manuscript/a.md").expect("the join"),
            &want,
            "the joiner ranges it back"
        );
        assert_eq!(h.counts[A].puts, 0, "no PUT on the upload path");
        assert_eq!(h.counts[B].puts, 0, "no PUT on the joiner");
        assert!(h.saved_state(A).parked.is_empty(), "nothing parks");
        let log = h.remote.write_log();
        assert!(!log.is_empty(), "a commit lands");
        let committed = log.last().expect("a commit").bytes.clone();
        let sealed_len = committed.len();
        assert!(sealed_len > 400, "the seal tops the cap");
        let parts = sealed_len.div_ceil(100);
        assert!(parts >= 2, "the seal slices to parts");
        match crash {
            None => {
                assert_eq!(log.len(), 1, "one commit lands");
                assert_eq!(
                    h.counts[A].uploads,
                    2 + parts,
                    "one create, every part once, one complete"
                );
                let ns: Vec<u32> = h.part_sends[A].iter().map(|(n, _)| *n).collect();
                let want_ns: Vec<u32> = (1..=parts as u32).collect();
                assert_eq!(ns, want_ns, "parts go in order, once each");
                let mut assembled = Vec::new();
                for (_, part) in &h.part_sends[A] {
                    assembled.extend_from_slice(part);
                }
                assert_eq!(assembled, committed, "the parts reassemble the commit");
                assert_eq!(
                    h.counts[B].ranges, parts,
                    "the joiner steps every span once"
                );
                assert_eq!(
                    h.counts[B].gets, 0,
                    "the listing says multipart, so the joiner ranges at once, with no whole GET first"
                );
            }
            Some(_) => {
                assert!(
                    h.counts[A].uploads >= 2 + parts,
                    "a crash costs at most re-sends, got {}",
                    h.counts[A].uploads
                );
                for n in 1..=parts as u32 {
                    assert!(
                        h.part_sends[A].iter().any(|(sent, _)| *sent == n),
                        "part {n} goes"
                    );
                }
                assert!(
                    h.counts[B].ranges >= parts,
                    "the joiner steps every span, got {}",
                    h.counts[B].ranges
                );
            }
        }
    }
    Scenario {
        name: "upload_round_trip_crash",
        hosted: true,
        devices: 2,
        setup_devices: 0,
        first_sync: true,
        steps: vec![
            ScriptStep {
                label: "cap",
                run: cap,
            },
            ScriptStep {
                label: "upload",
                run: upload,
            },
            ScriptStep {
                label: "join",
                run: join,
            },
        ],
        check,
        reask: None,
    }
}

#[test]
fn upload_round_trip_crash() {
    run(&sc_upload_round_trip_crash());
}

fn bulk_setup(h: &mut Harness) {
    for n in 0..6 {
        h.write(
            A,
            &format!("manuscript/f{n}.md"),
            scene(&format!("s1f{n}"), "body"),
            Origin::Kalem,
        );
    }
    h.advance(10_000);
    h.settle();
}

fn bulk_ask(h: &mut Harness) {
    for n in 0..5 {
        h.delete(A, &format!("manuscript/f{n}.md"), Origin::Kalem);
    }
    h.advance(10_000);
    let first = h.drive_all();
    let mut asks = if first.is_empty() {
        h.drive_all()
    } else {
        first
    };
    if asks.is_empty() && h.crashed {
        asks = h.drive_all();
    }
    assert_eq!(asks.len(), 1, "one ask");
    match &asks[0] {
        (dev, Ask::BulkDelete { n }) => {
            assert_eq!(*dev, A, "the deleter asks");
            assert_eq!(*n, 5, "five files counted");
        }
        _ => panic!("a bulk ask, not {:?}", asks[0].1),
    }
}

fn answer_delete_them(h: &mut Harness) {
    h.answer(A, AskId::BulkDelete, Choice::DeleteThem);
}

fn tombs(h: &mut Harness) {
    h.settle_answering(delete_them_again);
}

fn delete_them_again(_ask: &Ask) -> Choice {
    Choice::DeleteThem
}

fn bulk_setup_two(h: &mut Harness) {
    for n in 0..6 {
        h.write(
            A,
            &format!("manuscript/f{n}.md"),
            scene(&format!("s1f{n}"), "body"),
            Origin::Kalem,
        );
    }
    h.advance(10_000);
    h.settle();
}

fn bulk_tombs_land(h: &mut Harness) {
    for n in 0..5 {
        h.delete(B, &format!("manuscript/f{n}.md"), Origin::Kalem);
    }
    h.advance(10_000);
    let mut answered = false;
    for _ in 0..50 {
        match h.drive(B) {
            Step::Ask(Ask::BulkDelete { .. }) => {
                h.answer(B, AskId::BulkDelete, Choice::DeleteThem);
                answered = true;
            }
            Step::Ask(other) => panic!("a bulk ask, not {other:?}"),
            Step::Wait(_) => {
                if answered && h.remote_files().len() == 1 {
                    return;
                }
            }
            Step::Io(_) | Step::Persist { .. } => panic!("a drive ends at a terminal"),
        }
    }
    assert!(answered, "b asked");
    panic!("the tombs land");
}

fn bulk_ask_incoming(h: &mut Harness) {
    h.ping(A);
    h.advance(1_200);
    let first = h.drive_all();
    let mut asks = if first.is_empty() {
        h.drive_all()
    } else {
        first
    };
    if asks.is_empty() && h.crashed {
        asks = h.drive_all();
    }
    assert_eq!(asks.len(), 1, "one ask");
    match &asks[0] {
        (dev, Ask::BulkDelete { n }) => {
            assert_eq!(*dev, A, "the fetcher asks");
            assert_eq!(*n, 5, "five tombs counted");
        }
        _ => panic!("a bulk ask, not {:?}", asks[0].1),
    }
}

fn answer_keep_them(h: &mut Harness) {
    h.answer(A, AskId::BulkDelete, Choice::KeepThem);
}

fn kept(h: &mut Harness) {
    h.settle_answering(keep_them_again);
}

fn keep_them_again(_ask: &Ask) -> Choice {
    Choice::KeepThem
}

fn sc_bulk_delete_crash() -> Scenario {
    fn check(h: &mut Harness, _crash: Option<(usize, usize)>) {
        assert_eq!(
            h.remote_files().keys().collect::<Vec<_>>(),
            vec![&"manuscript/f5.md".to_owned()],
            "only the survivor stays live"
        );
        assert_eq!(h.local_files(A).len(), 1, "one file stands locally");
        assert!(h.counts[A].puts >= 11, "the tombs push");
        assert!(matches!(h.drive(A), Step::Wait(_)), "no ask at rest");
    }
    Scenario {
        name: "bulk_delete_crash",
        hosted: true,
        devices: 1,
        setup_devices: 1,
        first_sync: false,
        steps: vec![
            ScriptStep {
                label: "setup",
                run: bulk_setup,
            },
            ScriptStep {
                label: "ask",
                run: bulk_ask,
            },
            ScriptStep {
                label: "answer",
                run: answer_delete_them,
            },
            ScriptStep {
                label: "tombs",
                run: tombs,
            },
        ],
        check,
        reask: Some(delete_them_again),
    }
}

#[test]
fn bulk_delete_crash() {
    run(&sc_bulk_delete_crash());
}

fn sc_bulk_keep_them_crash() -> Scenario {
    fn check(h: &mut Harness, _crash: Option<(usize, usize)>) {
        for n in 0..6 {
            let path = format!("manuscript/f{n}.md");
            let want = scene(&format!("s1f{n}"), "body");
            assert_eq!(
                h.remote_files().get(&path).expect("the scene"),
                &want,
                "remote keeps {path}"
            );
            assert_eq!(
                h.local_files(A).get(&path).expect("the scene"),
                &want,
                "a keeps {path}"
            );
            assert_eq!(
                h.local_files(B).get(&path).expect("the scene"),
                &want,
                "b keeps {path}"
            );
        }
        assert!(h.counts[A].puts >= 11, "the uploads and the kept go");
        assert!(matches!(h.drive(A), Step::Wait(_)), "no ask at rest");
    }
    Scenario {
        name: "bulk_keep_them_crash",
        hosted: true,
        devices: 2,
        setup_devices: 2,
        first_sync: false,
        steps: vec![
            ScriptStep {
                label: "setup",
                run: bulk_setup_two,
            },
            ScriptStep {
                label: "tombs",
                run: bulk_tombs_land,
            },
            ScriptStep {
                label: "ask",
                run: bulk_ask_incoming,
            },
            ScriptStep {
                label: "answer",
                run: answer_keep_them,
            },
            ScriptStep {
                label: "kept",
                run: kept,
            },
        ],
        check,
        reask: Some(keep_them_again),
    }
}

#[test]
fn bulk_keep_them_crash() {
    run(&sc_bulk_keep_them_crash());
}

fn sc_refused_reads_pause_crash() -> Scenario {
    fn edit(h: &mut Harness) {
        h.write(
            A,
            "manuscript/a.md",
            scene("s1scene1", "body plus"),
            Origin::Kalem,
        );
    }
    fn refuse(h: &mut Harness) {
        h.remote.refuse_changes(500);
    }
    fn push_paused(h: &mut Harness) {
        h.advance(10_000);
        h.drive(A);
    }
    fn clear(h: &mut Harness) {
        h.remote.clear_changes_refusal();
    }
    fn update(h: &mut Harness) {
        h.app_updated(A, "1.0.1");
    }
    fn check(h: &mut Harness, _crash: Option<(usize, usize)>) {
        assert!(h.saved_state(A).pause.is_none(), "the update lifts it");
        let want = scene("s1scene1", "body plus");
        assert_eq!(
            h.remote_files().get("manuscript/a.md").expect("the scene"),
            &want,
            "the push goes on"
        );
        assert_eq!(
            h.local_files(A).get("manuscript/a.md").expect("the scene"),
            &want,
            "both sides agree"
        );
    }
    Scenario {
        name: "refused_reads_pause_crash",
        hosted: true,
        devices: 1,
        setup_devices: 1,
        first_sync: true,
        steps: vec![
            ScriptStep {
                label: "upload",
                run: upload_scene,
            },
            ScriptStep {
                label: "edit",
                run: edit,
            },
            ScriptStep {
                label: "refuse",
                run: refuse,
            },
            ScriptStep {
                label: "push_paused",
                run: push_paused,
            },
            ScriptStep {
                label: "clear",
                run: clear,
            },
            ScriptStep {
                label: "update",
                run: update,
            },
        ],
        check,
        reask: None,
    }
}

#[test]
fn refused_reads_pause_crash() {
    run(&sc_refused_reads_pause_crash());
}

fn sc_needs_update_crash() -> Scenario {
    fn plant(h: &mut Harness) {
        let key = h.key_of("manuscript/a.md", Some("s1scene1"));
        h.plant_rule2(
            &key,
            "manuscript/a.md",
            crate::model::Ident::parse("s1scene1"),
            scene("s1scene1", "body plus"),
        );
    }
    fn fetch_hold(h: &mut Harness) {
        h.ping(B);
        h.advance(1_200);
        h.drive(B);
    }
    fn update(h: &mut Harness) {
        h.app_updated(B, "1.0.1");
    }
    fn check(h: &mut Harness, crash: Option<(usize, usize)>) {
        match crash {
            None => assert_eq!(h.counts[B].gets, 2, "one GET per app version"),
            Some(_) => assert!(
                h.counts[B].gets <= 3,
                "at most one re-GET per crash, got {}",
                h.counts[B].gets
            ),
        }
        assert!(h.local_files(B).is_empty(), "nothing applies");
        let saved = h.saved_state(B);
        let hold = &saved.pending.values().next().expect("pending").hold;
        assert!(
            matches!(hold, Some(crate::state::PendingHold::NeedsUpdate { app }) if app == "1.0.1"),
            "the hold names the new app"
        );
    }
    Scenario {
        name: "needs_update_crash",
        hosted: true,
        devices: 2,
        setup_devices: 1,
        first_sync: true,
        steps: vec![
            ScriptStep {
                label: "upload",
                run: upload_scene,
            },
            ScriptStep {
                label: "plant",
                run: plant,
            },
            ScriptStep {
                label: "join",
                run: join_late,
            },
            ScriptStep {
                label: "fetch_hold",
                run: fetch_hold,
            },
            ScriptStep {
                label: "update",
                run: update,
            },
        ],
        check,
        reask: None,
    }
}

#[test]
fn needs_update_crash() {
    run(&sc_needs_update_crash());
}

fn land_a_first(h: &mut Harness) {
    h.advance(10_000);
    h.drive(A);
    h.ping(B);
    h.advance(1_200);
    h.settle();
}

fn land_b_first(h: &mut Harness) {
    h.advance(10_000);
    h.drive(B);
    h.ping(A);
    h.advance(1_200);
    h.settle();
}

type TwoMoveEnds = (
    &'static str,
    fn(&mut Harness),
    fn(&mut Harness, Option<(usize, usize)>),
);

fn sc_partitioned_two_move_crash(first: usize) -> Scenario {
    fn upload_one(h: &mut Harness) {
        h.write(
            A,
            "manuscript/a.md",
            scene("s1scene1", "body"),
            Origin::Kalem,
        );
        h.settle();
    }
    fn partition(h: &mut Harness) {
        h.remote.set_partitioned(true);
    }
    fn move_a_to_p(h: &mut Harness) {
        h.rename(A, "manuscript/a.md", "manuscript/p.md", Origin::Kalem);
    }
    fn move_b_to_q(h: &mut Harness) {
        h.rename(B, "manuscript/a.md", "manuscript/q.md", Origin::Kalem);
    }
    fn heal(h: &mut Harness) {
        h.remote.set_partitioned(false);
    }
    fn check_a_first(h: &mut Harness, crash: Option<(usize, usize)>) {
        check_two_move(h, "manuscript/p.md", 2, 0, crash);
    }
    fn check_b_first(h: &mut Harness, crash: Option<(usize, usize)>) {
        check_two_move(h, "manuscript/q.md", 1, 1, crash);
    }
    let (name, land, check): TwoMoveEnds = if first == A {
        ("partitioned_two_move_crash", land_a_first, check_a_first)
    } else {
        (
            "partitioned_two_move_crash_b_first",
            land_b_first,
            check_b_first,
        )
    };
    Scenario {
        name,
        hosted: true,
        devices: 2,
        setup_devices: 2,
        first_sync: true,
        steps: vec![
            ScriptStep {
                label: "upload",
                run: upload_one,
            },
            ScriptStep {
                label: "partition",
                run: partition,
            },
            ScriptStep {
                label: "move_a",
                run: move_a_to_p,
            },
            ScriptStep {
                label: "move_b",
                run: move_b_to_q,
            },
            ScriptStep {
                label: "heal",
                run: heal,
            },
            ScriptStep {
                label: "land",
                run: land,
            },
        ],
        check,
        reask: None,
    }
}

fn check_two_move(
    h: &mut Harness,
    winner: &str,
    puts_a: usize,
    puts_b: usize,
    crash: Option<(usize, usize)>,
) {
    let want = scene("s1scene1", "body");
    for (name, files) in [
        ("remote", h.remote_files()),
        ("a", h.local_files(A)),
        ("b", h.local_files(B)),
    ] {
        assert_eq!(files.len(), 1, "{name} holds one file");
        assert_eq!(
            files.get(winner).expect("the winner's path"),
            &want,
            "{name} follows the first landing"
        );
    }
    assert!(
        h.conflict_copies(A).is_empty() && h.conflict_copies(B).is_empty(),
        "no copy on either move"
    );
    if crash.is_none() {
        assert_eq!(h.counts[A].puts, puts_a, "a pushes its landed moves");
        assert_eq!(h.counts[B].puts, puts_b, "b pushes its landed moves");
    }
}

#[test]
fn partitioned_two_move_crash() {
    run(&sc_partitioned_two_move_crash(A));
}

#[test]
fn partitioned_two_move_crash_b_first() {
    run(&sc_partitioned_two_move_crash(B));
}
