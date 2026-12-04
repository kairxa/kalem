use serde_json::json;

use super::kit::*;
use crate::core::ai::log::captured;
use crate::core::ai::model::*;

const IN_COMMENT: &str = "CANARY-COMMENT-1a2b";
const IN_HTML: &str = "CANARY-HTML-3c4d";
const OTHER_SCENE: &str = "CANARY-OTHER-5e6f";
const IN_LORE: &str = "CANARY-LORE-7a8b";
const IN_QUESTION: &str = "CANARY-QUESTION-9c0d";
const IN_REPLY: &str = "CANARY-REPLY-2e4f";
const KEY: &str = "sk-ant-CANARY-KEY-m9b-6a7b";

fn kit() -> Kit {
    let k = Kit::new();
    let edit = |rel: &str, from: &str, to: &str| {
        let p = k.root.join(rel);
        let t = std::fs::read_to_string(&p).unwrap();
        assert!(t.contains(from), "{rel}");
        std::fs::write(&p, t.replacen(from, to, 1)).unwrap();
    };
    edit(
        "manuscript/kedatangan/stasiun.md",
        "Dia teringat Kai.",
        &format!("Dia teringat Kai.{{>>{IN_COMMENT}<<}} <!-- {IN_HTML} -->"),
    );
    edit(
        "manuscript/kedatangan/rooftop.md",
        "The city hummed",
        &format!("The city {OTHER_SCENE} hummed"),
    );
    edit(
        "codex/lore/The Lantern Rite.md",
        "Once a year.",
        &format!("Once a year. {IN_LORE}"),
    );
    k.memory(STASIUN, "Mara waits.", &["Pak Darto"], true);
    k.memory(ROOFTOP, "Kai leaves.", &["Pak Darto"], true);
    k
}

#[test]
fn comments_and_other_scenes_never_go() {
    let k = kit();
    k.t.ai.key_set(AiProviderId::Anthropic, KEY).unwrap();
    let m = AiModelRef {
        provider: AiProviderId::Anthropic,
        model: "claude-haiku-4-5".into(),
    };
    k.grant_all(AiProviderId::Anthropic);
    *k.default.lock().unwrap() = format!(r#"[{{"quote":"{IN_REPLY}","note":"n"}}]"#);
    let mut asked = Vec::new();
    for task in every_kind() {
        let task = match task {
            AiTask::Ask { .. } => AiTask::Ask {
                question: format!("Who is {IN_QUESTION}?"),
            },
            t => t,
        };
        let n = k.chats().len();
        k.run(&m, &task);
        let chats = k.chats();
        assert_eq!(chats.len(), n + 1, "{task:?}");
        let r = chats.last().unwrap();
        let all = r.all_text();
        assert!(
            !all.contains(IN_COMMENT) && !all.contains(IN_HTML),
            "{task:?}"
        );
        let single = !matches!(task, AiTask::Ask { .. } | AiTask::Codex {});
        if single {
            assert!(!all.contains(OTHER_SCENE), "{task:?}: another scene");
        }
        if matches!(task, AiTask::Continuity { .. }) {
            assert!(all.contains(IN_LORE), "a link: false entry is checked");
        }
        if let AiTask::Ask { .. } = task {
            assert!(all.contains(OTHER_SCENE), "Ask reads the whole book");
            asked.push(all.clone());
        }
        assert_eq!(r.header("x-api-key"), Some(KEY));
        let body = String::from_utf8_lossy(&r.body);
        assert!(!body.contains(KEY) && !r.target.contains(KEY), "{task:?}");
    }
    assert_eq!(asked.len(), 1);
    let o = Kit::ollama();
    *k.default.lock().unwrap() =
        json!({"summary": "s", "who": [], "where": [], "when": "", "changes": []}).to_string();
    let n = k.chats().len();
    k.t.ai
        .memory_build(
            &k.book(),
            &k.root,
            &o,
            AiMemoryScope::All,
            5,
            &|| None,
            &mut |_| {},
        )
        .unwrap();
    let chats = k.chats();
    assert_eq!(chats.len() - n, 4);
    for r in &chats[n..] {
        assert!(!r.all_text().contains(IN_COMMENT) && !r.all_text().contains(IN_HTML));
    }
    let log = captured();
    for c in [
        IN_COMMENT,
        IN_HTML,
        OTHER_SCENE,
        IN_LORE,
        IN_QUESTION,
        IN_REPLY,
        KEY,
    ] {
        assert!(!log.contains(c), "{c} in the log");
    }
}

#[test]
fn asks_context_holds_no_comment() {
    let k = kit();
    let b = k.book();
    let (fresh, _) = crate::core::ai::tasks::memories(&crate::core::fs::StdFs, &k.root, &b);
    for budget in [100_000, 120, 60] {
        let c = crate::core::ai::context::assemble(&b, &fresh, budget, "Kai teringat");
        assert!(
            !c.text.contains(IN_COMMENT) && !c.text.contains(IN_HTML),
            "{budget}"
        );
    }
}
