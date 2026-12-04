use super::kit::*;
use crate::core::ai::model::*;
use crate::core::ai::tasks::{self, ALL};
use crate::core::ai::tokens::tokens;

#[test]
fn every_kinds_estimate_is_its_request() {
    let k = Kit::new();
    k.memory(STASIUN, "Mara waits at Gambir.", &["Pak Darto"], true);
    k.memory(ROOFTOP, "Kai says goodbye.", &["Pak Darto"], true);
    let m = k.anthropic();
    k.grant_all(AiProviderId::Anthropic);
    for task in every_kind() {
        let kind = tasks::kind_of(&task);
        let before = k.chats().len();
        let e = k.estimate(&m, &task);
        assert_eq!(
            k.chats().len(),
            before,
            "{kind:?}: an estimate sends nothing"
        );
        assert_eq!(e.kind, kind);
        assert_eq!(e.requests, 1, "{kind:?}");
        assert!(e.fits && e.cloud && !e.consent_needed, "{kind:?}");
        assert_eq!(e.context, 200_000);
        let (expected, _) = tasks::caps(kind);
        assert_eq!(e.output_tokens, expected, "{kind:?}");
        let usd = (e.input_tokens as f64 + e.output_tokens as f64 * 5.0) / 1e6;
        assert_eq!(e.cost_usd, Some((usd * 1e6).round() / 1e6), "{kind:?}");
        k.run(&m, &task);
        let chats = k.chats();
        assert_eq!(chats.len(), before + 1, "{kind:?}");
        let (i, s, input, _) = sent(chats.last().unwrap());
        assert_eq!(
            e.input_tokens,
            tokens(&i) + s.as_deref().map_or(0, tokens) + tokens(&input),
            "{kind:?}"
        );
        if matches!(
            kind,
            AiTaskKind::Continuity | AiTaskKind::Ask | AiTaskKind::Codex
        ) {
            assert!(s.is_some(), "{kind:?}");
        }
    }
    assert_eq!(ALL.len(), 6);
}

#[test]
fn prices_sends_and_flags() {
    let k = Kit::new();
    let o = Kit::ollama();
    let e = k.estimate(&o, &continuity(&[ROOFTOP]));
    assert_eq!(e.cost_usd, None);
    assert!(!e.cloud && !e.consent_needed && e.missing_sends.is_empty());
    use AiSend::*;
    assert_eq!(e.sends, [SceneTitles, SceneText, CodexEntries, LoreEntries]);
    assert_eq!((e.entries, e.lore), (3, 1));
    let chatgpt = AiModelRef {
        provider: AiProviderId::Chatgpt,
        model: "gpt-5".into(),
    };
    let e = k.estimate(&chatgpt, &feedback(STASIUN));
    assert_eq!(e.cost_usd, None);
    assert!(e.cloud && e.consent_needed);
    let e = k.estimate(&o, &AiTask::Codex {});
    assert!(e.memory_needed);
    assert_eq!(e.reason, Some(AiTaskBlock::NoMemory));
    assert_eq!(e.requests, 0);
    let path = k.root.join("manuscript/departure/café.md");
    let text = std::fs::read_to_string(&path).unwrap();
    let front = &text[..text.rfind("---\n").unwrap() + 4];
    std::fs::write(&path, format!("{front}{}\n", "kata ".repeat(2_001))).unwrap();
    let k2 = k;
    let e = k2.estimate(&o, &edit(CAFE));
    assert!(!e.fits);
    assert_eq!(e.reason, Some(AiTaskBlock::EditTooLong));
    assert_eq!(e.words, 2_001);
    let a = k2.run(&o, &edit(CAFE));
    assert_eq!(a.failure, Some(AiFailure::ContextTooLong));
    assert_eq!(a.detail.as_deref(), Some("edit_too_long"));
    assert!(k2.chats().is_empty());
}

#[test]
fn bad_tasks_reject() {
    let k = Kit::new();
    let o = Kit::ollama();
    let b = k.book();
    let est = |t: &AiTask| {
        k.t.ai
            .task_estimate(&b, &k.root, &o, t)
            .map_err(crate::core::tests::kind_of)
    };
    assert_eq!(est(&feedback("nope0000")).unwrap_err(), "not_found");
    assert_eq!(est(&synopsis(&["nope0000"])).unwrap_err(), "not_found");
    assert_eq!(est(&ask("   ")).unwrap_err(), "invalid");
    let two = AiTask::Continuity {
        ids: vec![STASIUN.into(), ROOFTOP.into()],
        range: Some(AiRange { start: 0, end: 3 }),
    };
    assert_eq!(est(&two).unwrap_err(), "invalid");
    let backwards = AiTask::Feedback {
        id: STASIUN.into(),
        range: Some(AiRange { start: 9, end: 3 }),
        focus: None,
    };
    assert_eq!(est(&backwards).unwrap_err(), "invalid");
}
