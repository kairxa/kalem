use std::time::{Duration, Instant};

use serde_json::json;

use super::kit::*;
use crate::ai::model::*;
use crate::ai::reasoning::HEADROOM;
use crate::ai::tasks::{self, ALL};
use kalem_core::model::CodexKind;

#[test]
fn all_lists_every_kind() {
    for k in ALL {
        match k {
            AiTaskKind::Synopsis
            | AiTaskKind::Continuity
            | AiTaskKind::Feedback
            | AiTaskKind::Edit
            | AiTaskKind::Ask
            | AiTaskKind::Codex => {}
        }
    }
    assert_eq!(ALL.len(), 6);
    for (t, k) in every_kind().iter().zip(ALL) {
        assert_eq!(tasks::kind_of(t), k);
    }
}

#[test]
fn every_kind_needs_consent_on_a_cloud_model() {
    let k = Kit::new();
    k.memory(STASIUN, "Mara waits.", &["Pak Darto"], true);
    k.memory(ROOFTOP, "Kai leaves.", &["Pak Darto"], true);
    let m = k.anthropic();
    for task in every_kind() {
        let a = k.run(&m, &task);
        assert_eq!(
            (a.state, a.failure),
            (AiTaskState::Stopped, Some(AiFailure::ConsentRequired)),
            "{task:?}"
        );
        assert_eq!(k.chats().len(), 0, "{task:?}");
        let e = k.estimate(&m, &task);
        assert!(e.consent_needed && e.cloud, "{task:?}");
        assert_eq!(e.missing_sends, e.sends, "{task:?}");
    }
}

#[test]
fn consent_covers_the_kinds_it_showed() {
    let k = Kit::new();
    let m = k.anthropic();
    k.memory(STASIUN, "Mara waits.", &[], true);
    use AiSend::*;
    k.grant(AiProviderId::Anthropic, &[SceneTitles, SceneText]);
    let a = k.run(&m, &feedback(ROOFTOP));
    assert_eq!(a.state, AiTaskState::Empty);
    assert_eq!(k.chats().len(), 1);
    let e = k.estimate(&m, &continuity(&[ROOFTOP]));
    assert_eq!(e.missing_sends, [Synopses, CodexEntries, LoreEntries]);
    let a = k.run(&m, &continuity(&[ROOFTOP]));
    assert_eq!(a.failure, Some(AiFailure::ConsentRequired));
    assert_eq!(k.chats().len(), 1, "nothing more sent");
    k.grant(
        AiProviderId::Anthropic,
        &[Synopses, CodexEntries, LoreEntries],
    );
    assert!(!k.estimate(&m, &continuity(&[ROOFTOP])).consent_needed);
    assert!(!k.estimate(&m, &feedback(ROOFTOP)).consent_needed);
    let b = k.book();
    k.t.ai
        .consent_revoke(&b.project_id, AiProviderId::Anthropic)
        .unwrap();
    assert_eq!(
        k.estimate(&m, &feedback(ROOFTOP)).missing_sends,
        [SceneTitles, SceneText]
    );

    k.t.ai
        .edit_settings(|f| {
            f.consents
                .insert(b.project_id.clone(), vec![AiProviderId::Anthropic]);
            Ok(())
        })
        .unwrap();
    assert!(!k.estimate(&m, &edit(CAFE)).consent_needed);
    assert_eq!(
        k.estimate(&m, &ask("Who waits?")).missing_sends,
        [Synopses],
        "the memory kinds were shown then, synopses weren't"
    );
    k.grant(AiProviderId::Anthropic, &[Synopses]);
    assert!(!k.estimate(&m, &ask("Who waits?")).consent_needed);
    assert!(!k.estimate(&m, &edit(CAFE)).consent_needed);
}

#[test]
fn credentials_fit_and_local_models() {
    let k = Kit::new();
    let o = Kit::ollama();
    let e = k.estimate(&o, &feedback(STASIUN));
    assert!(!e.cloud && !e.consent_needed);
    assert_eq!(e.context, 32_768, "llama3.2's 131,072 is capped");
    assert_eq!(k.run(&o, &feedback(STASIUN)).state, AiTaskState::Empty);
    let req = &k.chats()[0];
    assert_eq!(req.json()["options"]["num_ctx"], json!(32_768));

    let m = AiModelRef {
        provider: AiProviderId::Anthropic,
        model: "claude-haiku-4-5".into(),
    };
    k.grant_all(AiProviderId::Anthropic);
    let a = k.run(&m, &edit(STASIUN));
    assert_eq!(a.failure, Some(AiFailure::NoCredentials));
    assert_eq!(a.state, AiTaskState::Stopped);
    assert_eq!(k.chats().len(), 1);

    k.t.ai
        .key_set(AiProviderId::Anthropic, "sk-ant-test")
        .unwrap();
    k.t.ai
        .settings_set(&AiSettingsPatch {
            add_custom: Some(AiCustomModel {
                provider: AiProviderId::Anthropic,
                id: "tiny".into(),
                context: Some(4_000),
            }),
            ..Default::default()
        })
        .unwrap();
    let tiny = AiModelRef {
        provider: AiProviderId::Anthropic,
        model: "tiny".into(),
    };
    let e = k.estimate(&tiny, &continuity(&[STASIUN]));
    assert!(!e.fits);
    assert_eq!(e.reason, Some(AiTaskBlock::TooLong));
    let a = k.run(&tiny, &continuity(&[STASIUN]));
    assert_eq!(
        (a.state, a.failure),
        (AiTaskState::Failed, Some(AiFailure::ContextTooLong))
    );
    assert_eq!(k.chats().len(), 1, "nothing sent");
}

#[test]
fn one_task_at_a_time_and_builds_are_separate() {
    let k = Kit::new();
    let o = Kit::ollama();
    k.push([Step::Stall]);
    std::thread::scope(|sc| {
        let (ai, root, b) = (&k.t.ai, &k.root, k.book());
        let o2 = o.clone();
        let run = sc.spawn(move || {
            ai.run_task(&b, root, &o2, &feedback(STASIUN), 7, &mut |_| {})
                .unwrap()
        });
        let start = Instant::now();
        while k.chats().is_empty() && start.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(5));
        }
        let second = k.run_with(&o, &feedback(ROOFTOP), &mut |_| {});
        assert_eq!(
            kalem_core::test_support::kind_of(second.unwrap_err()),
            "busy"
        );
        *k.default.lock().unwrap() =
            json!({"summary": "s", "who": [], "where": [], "when": "", "changes": []}).to_string();
        let b = k.book();
        let built =
            k.t.ai
                .memory_build(
                    &b,
                    &k.root,
                    &o,
                    AiMemoryScope::All,
                    3,
                    &|| None,
                    &mut |_| {},
                )
                .unwrap();
        assert_eq!(built.built, 4, "a running task blocks no build");
        k.t.ai.task_cancel(7);
        let a = run.join().unwrap();
        assert_eq!(a.state, AiTaskState::Cancelled);
    });
    *k.default.lock().unwrap() = "[]".into();
    assert_eq!(k.run(&o, &feedback(ROOFTOP)).state, AiTaskState::Empty);

    k.push([Step::Stall]);
    std::thread::scope(|sc| {
        let n = k.chats().len();
        let (ai, root, b) = (&k.t.ai, &k.root, k.book());
        let o2 = o.clone();
        let build = sc.spawn(move || {
            ai.memory_build(&b, root, &o2, AiMemoryScope::All, 4, &|| None, &mut |_| {})
        });
        let start = Instant::now();
        while k.chats().len() == n && start.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(5));
        }
        let a = k.run(&o, &feedback(ROOFTOP));
        assert_eq!(a.state, AiTaskState::Empty, "a held build blocks no task");
        k.t.ai.memory_cancel(4);
        assert!(build.join().unwrap().unwrap().cancelled);
    });
}

#[test]
fn exact_requests() {
    let k = Kit::new();
    let m = k.anthropic();
    k.grant_all(AiProviderId::Anthropic);
    k.replies(&["[]", "[]"]);
    k.run(&m, &continuity(&[KEDATANGAN]));
    let chats = k.chats();
    assert_eq!(chats.len(), 2);
    let (i0, s0, in0, max0) = sent(&chats[0]);
    let (_, s1, in1, _) = sent(&chats[1]);
    assert_eq!(i0, tasks::prompt(AiTaskKind::Continuity));
    assert_eq!(max0, Some(4_000 + HEADROOM as u64));
    assert_eq!(s0, s1, "the shared block is the same for every scene");
    let block = s0.unwrap();
    assert_eq!(
        block,
        "### k41ar1n0\tcharacter\tKai\nAliases: \nSummary: \n\n\n\
         ### l4nt3rn0\tlore\tThe Lantern Rite\nAliases: Lantern Rite; upacara lentera\nSummary: Paper lanterns on the water.\nOnce a year.\n\n\
         ### m4ta8ke1\tcharacter\tMara Kisaragi\nAliases: Mara\nSummary: Comes home to Jakarta.\nShe keeps the ferry timetable.\n\n"
    );
    let sys = &chats[0].json()["system"];
    assert_eq!(sys[1]["cache_control"], json!({"type": "ephemeral"}));
    assert_eq!(
        in0,
        "Scene id: k7f3q2xd\nTitle: Stasiun Gambir\n\nHujan mengguyur atap peron. {==Mara memeriksa ponselnya lagi.==}\n\nDia teringat Kai.[^1]\n\n[^1]: Gema adegan di atap.\n"
    );
    assert!(in1.starts_with("Scene id: r8w1n0te\nTitle: The Rooftop\n\n"));

    let range = AiRange { start: 0, end: 27 };
    k.replies(&["[]", "[]"]);
    k.run(
        &m,
        &AiTask::Feedback {
            id: STASIUN.into(),
            range: Some(range),
            focus: Some("  pacing ".into()),
        },
    );
    k.run(
        &m,
        &AiTask::Edit {
            id: STASIUN.into(),
            range: Some(AiRange {
                start: 28,
                end: 115,
            }),
            instruction: Some("tighter".into()),
        },
    );
    let chats = k.chats();
    assert_eq!(
        sent(&chats[2]).2,
        "Title: Stasiun Gambir\n\nHujan mengguyur atap peron.\n\nFocus: pacing"
    );
    let (i3, s3, in3, max3) = sent(&chats[3]);
    assert_eq!(i3, tasks::prompt(AiTaskKind::Edit));
    assert_eq!((s3, max3), (None, Some(4_000 + HEADROOM as u64)));
    assert_eq!(
        in3,
        "Title: Stasiun Gambir\n\n{==Mara memeriksa ponselnya lagi.==}\n\nDia teringat Kai.[^1]\n\nInstruction: tighter"
    );
}

#[test]
fn codex_block_and_chatgpt_body() {
    let k = Kit::new();
    k.memory(STASIUN, "Mara waits.", &["Pak Darto"], true);
    k.memory(ROOFTOP, "Kai leaves.", &["pak darto"], false);
    let o = Kit::ollama();
    k.replies(&["[]", "[]"]);
    k.run(&o, &AiTask::Codex {});
    k.run(&o, &AiTask::Codex {});
    let c = k.chats();
    assert_eq!(sent(&c[0]).1, sent(&c[1]).1);
    assert_eq!(
        sent(&c[0]).1.unwrap(),
        "k41ar1n0\tcharacter\tKai\t\nl4nt3rn0\tlore\tThe Lantern Rite\tLantern Rite; upacara lentera\nm4ta8ke1\tcharacter\tMara Kisaragi\tMara\n"
    );
    assert!(sent(&c[0]).2.starts_with("Pak Darto\t2\t"));
    let b = k.book();
    let lore = b
        .entries
        .iter()
        .find(|e| e.kind == CodexKind::Lore)
        .unwrap();
    assert!(!lore.link);
    let block = tasks::entries_block(&b.entries).unwrap();
    assert!(block.contains("The Lantern Rite"));
}

#[test]
fn batches() {
    let k = Kit::new();
    let o = Kit::ollama();
    k.replies(&[
        r#"[{"quote":"Hujan","problem":"p","entries":[]}]"#,
        "not json",
    ]);
    let mut progress = Vec::new();
    let a = k
        .run_with(&o, &continuity(&[KEDATANGAN, DEPARTURE]), &mut |p| {
            progress.push((p.done, p.total, p.id))
        })
        .unwrap();
    assert_eq!(a.state, AiTaskState::Partial);
    assert_eq!(
        a.failed,
        [AiMemoryFailed {
            id: ROOFTOP.into(),
            failure: AiFailure::BadResponse
        }]
    );
    let Some(AiTaskResult::Notes { docs }) = &a.result else {
        panic!("{a:?}")
    };
    let ids: Vec<&str> = docs.iter().map(|d| d.doc.as_str()).collect();
    assert_eq!(
        ids,
        [STASIUN, CAFE, EKI],
        "in binder order, failed ones out"
    );
    assert_eq!(
        progress,
        [
            (0, 4, Some(STASIUN.to_string())),
            (1, 4, Some(ROOFTOP.to_string())),
            (2, 4, Some(CAFE.to_string())),
            (3, 4, Some(EKI.to_string())),
            (4, 4, None)
        ]
    );
    k.push([
        Step::Text("[]".into()),
        Step::Status(
            400,
            json!({"error": {"type": "billing_error", "message": "no credit"}}),
        ),
    ]);
    let m = k.anthropic();
    k.grant_all(AiProviderId::Anthropic);
    let n = k.chats().len();
    let a = k.run(&m, &continuity(&[KEDATANGAN, DEPARTURE]));
    assert_eq!(
        (a.state, a.failure),
        (AiTaskState::Stopped, Some(AiFailure::UsageLimit))
    );
    assert_eq!(k.chats().len() - n, 2, "nothing after the stop");
    let Some(AiTaskResult::Notes { docs }) = &a.result else {
        panic!("{a:?}")
    };
    assert_eq!(docs.len(), 1);

    let book = k.book();
    let plan = |b: &crate::ai::book::Book| {
        let (fresh, all) = tasks::memories(&kalem_core::fs::StdFs, &k.root, b);
        tasks::plan(
            b,
            &synopsis(&[STASIUN, KEDATANGAN]),
            &tasks::Facts {
                fresh: &fresh,
                all: &all,
                dismissed: &Default::default(),
                context: 32_768,
                model: "llama3.2",
            },
        )
        .unwrap()
    };
    let p1 = plan(&book);
    assert_eq!(p1.requests.len(), 2);
    let first: Vec<&str> = p1.requests.iter().map(|r| r.target.as_str()).collect();
    assert_eq!(first, [KEDATANGAN, STASIUN], "binder order");
    assert!(
        p1.requests[0]
            .req
            .input
            .contains("Mara menunggu kereta terakhir.")
    );
}

#[test]
fn a_cancel_before_the_job_starts_sends_nothing() {
    let k = Kit::new();
    let o = Kit::ollama();
    k.t.ai.task_cancel(7);
    let a = k.run(&o, &edit(STASIUN));
    assert_eq!(a.state, AiTaskState::Cancelled);
    assert!(a.result.is_none());
    assert!(k.chats().is_empty(), "nothing is sent");
    k.push([Step::Text("[]".into())]);
    let b = k.run(&o, &edit(STASIUN));
    assert_ne!(b.state, AiTaskState::Cancelled);
    assert_eq!(k.chats().len(), 1);
}

#[test]
fn cancel_during_a_stall() {
    let k = Kit::new();
    let o = Kit::ollama();
    let before = k.tree();
    k.push([Step::Stall]);
    std::thread::scope(|sc| {
        let (ai, root, b) = (&k.t.ai, &k.root, k.book());
        let o2 = o.clone();
        let run = sc.spawn(move || {
            ai.run_task(&b, root, &o2, &edit(STASIUN), 7, &mut |_| {})
                .unwrap()
        });
        let start = Instant::now();
        while k.chats().is_empty() && start.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(5));
        }
        k.t.ai.task_cancel(7);
        let a = run.join().unwrap();
        assert_eq!(a.state, AiTaskState::Cancelled);
        assert!(a.result.is_none());
    });
    assert_eq!(k.tree(), before);
}
