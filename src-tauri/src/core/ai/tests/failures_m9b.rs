use std::time::{Duration, Instant};

use serde_json::json;

use super::kit::*;
use super::{FakeBrowser, test_ai};
use crate::core::ai::http::{Endpoints, Net};
use crate::core::ai::model::*;
use crate::core::ai::tasks;
use crate::core::model::CheckpointReason;

fn kit() -> Kit {
    let mut k = Kit::new();
    let mut t = super::fake::test_timeouts();
    t.first_byte = Duration::from_millis(400);
    t.total = Duration::from_millis(600);
    t.ollama_total = Duration::from_millis(600);
    k.t = test_ai(
        Net::new(Endpoints::at(&k.fake.url), t, false),
        FakeBrowser::idle(),
    );
    k.t.ai
        .settings_set(&AiSettingsPatch {
            ollama_endpoint: Some(k.fake.url.clone()),
            ..Default::default()
        })
        .unwrap();
    let repos = k.tmp.path().join("appdata/repos");
    crate::core::tests::with_history(&mut k.p, &repos);
    k.p.history_checkpoint(CheckpointReason::Manual).unwrap();
    k.memory(STASIUN, "Mara waits.", &["Pak Darto"], true);
    k.memory(ROOFTOP, "Kai leaves.", &["Pak Darto"], true);
    k
}

fn bad_for(kind: AiTaskKind) -> &'static str {
    match kind {
        AiTaskKind::Synopsis | AiTaskKind::Ask => "   ",
        _ => "I cannot answer that.",
    }
}

#[test]
fn failures_and_cancel_write_nothing() {
    let k = kit();
    let m = k.anthropic();
    k.grant_all(AiProviderId::Anthropic);
    let before = k.tree();
    let versions = k.p.history_list(None).unwrap().len();
    let mut seen = 0;
    for task in every_kind() {
        let kind = tasks::kind_of(&task);
        let cases: Vec<(&str, Vec<Step>, AiFailure)> = vec![
            (
                "usage_limit",
                vec![Step::Status(
                    400,
                    json!({"type": "error", "error": {"type": "billing_error", "message": "x"}}),
                )],
                AiFailure::UsageLimit,
            ),
            (
                "rate_limited",
                vec![Step::RetryAfter(30)],
                AiFailure::RateLimited,
            ),
            ("timeout", vec![Step::Stall], AiFailure::Timeout),
            (
                "bad_response",
                vec![Step::Text(bad_for(kind).into())],
                AiFailure::BadResponse,
            ),
        ];
        for (name, steps, want) in cases {
            let n = k.chats().len();
            k.push(steps);
            let start = Instant::now();
            let a = k.run(&m, &task);
            assert_eq!(a.failure, Some(want), "{kind:?} {name}");
            assert!(
                matches!(a.state, AiTaskState::Failed | AiTaskState::Stopped),
                "{kind:?} {name}: {:?}",
                a.state
            );
            assert!(a.result.is_none(), "{kind:?} {name}");
            assert_eq!(k.chats().len(), n + 1, "{kind:?} {name}: no retry");
            if name == "rate_limited" {
                assert!(start.elapsed() < Duration::from_secs(10), "no 30 s wait");
            }
            assert_eq!(k.tree(), before, "{kind:?} {name}");
            seen += 1;
        }
        k.push([Step::Stall]);
        let n = k.chats().len();
        std::thread::scope(|sc| {
            let (ai, root, b) = (&k.t.ai, &k.root, k.book());
            let (m2, t2) = (m.clone(), task.clone());
            let run = sc.spawn(move || ai.run_task(&b, root, &m2, &t2, 9, &mut |_| {}));
            let start = Instant::now();
            while k.chats().len() == n && start.elapsed() < Duration::from_secs(5) {
                std::thread::sleep(Duration::from_millis(2));
            }
            k.t.ai.task_cancel(9);
            let a = run.join().unwrap().unwrap();
            assert!(
                matches!(a.state, AiTaskState::Cancelled | AiTaskState::Failed),
                "{kind:?} cancel: {a:?}"
            );
        });
        assert_eq!(k.tree(), before, "{kind:?} cancel");
        seen += 1;
    }
    assert_eq!(seen, 30);
    assert_eq!(
        k.p.history_list(None).unwrap().len(),
        versions,
        "no version"
    );
}

#[test]
fn network_failures_write_nothing() {
    let k = kit();
    k.t.ai
        .settings_set(&AiSettingsPatch {
            ollama_endpoint: Some("http://127.0.0.1:9".into()),
            ..Default::default()
        })
        .unwrap();
    let before = k.tree();
    for task in every_kind() {
        let a = k.run(&Kit::ollama(), &task);
        assert_eq!(a.failure, Some(AiFailure::Network), "{task:?}");
        assert_eq!(a.state, AiTaskState::Failed);
    }
    assert_eq!(k.tree(), before);
}

#[test]
fn a_success_writes_nothing_either() {
    let k = kit();
    let o = Kit::ollama();
    let before = k.tree();
    let versions = k.p.history_list(None).unwrap().len();
    let replies = [
        "Mara waits at Gambir.",
        r#"[{"quote":"Hujan mengguyur","problem":"p","entries":["Mara"]}]"#,
        r#"[{"quote":"Hujan mengguyur","note":"n"}]"#,
        r#"[{"old":"mengguyur","new":"membasahi","why":"w"}]"#,
        r#"Mara [S1 "Hujan mengguyur"]."#,
        r#"[{"name":"Pak Darto","kind":"character","of":null}]"#,
    ];
    for (task, reply) in every_kind().into_iter().zip(replies) {
        k.replies(&[reply]);
        let a = k.run(&o, &task);
        assert_eq!(a.state, AiTaskState::Done, "{task:?}: {a:?}");
        assert_eq!(k.tree(), before, "{task:?}");
    }
    assert_eq!(k.p.history_list(None).unwrap().len(), versions);
}
