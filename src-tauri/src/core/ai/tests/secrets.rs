use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use serde_json::json;

use super::chatgpt::{ISSUED, Scenario, rig};
use super::fake::{Fake, Reply};
use super::memory::project;
use super::{all_text, with_fake};
use crate::core::IpcError;
use crate::core::ai::book;
use crate::core::ai::log::captured;
use crate::core::ai::model::*;
use crate::core::ai::secrets::SecretStore;
use crate::core::ai::service::lock;
use crate::core::error::ErrorKind;
use crate::core::fs::StdFs;

const CANARY: &str = "sk-ant-CANARY-KEY-7f3a91";

fn json<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_string(v).unwrap()
}

#[test]
fn key_rules() {
    let fake = Fake::start(|_| Reply::text(200, ""));
    let t = with_fake(&fake);
    assert_eq!(t.secrets.service(), "kalem-ai-dev");
    let st =
        t.ai.key_set(AiProviderId::Anthropic, &format!("  {CANARY}\n"))
            .unwrap();
    assert!(st.connected);
    assert_eq!(
        t.secrets.all(),
        [("anthropic".to_string(), CANARY.to_string())]
    );
    for (p, key) in [
        (AiProviderId::Openai, ""),
        (AiProviderId::Openai, "   "),
        (AiProviderId::Openai, "sk two words-CANARY"),
        (AiProviderId::Openai, "sk-tab\tCANARY"),
        (AiProviderId::Openai, "sk-ctl\u{7}CANARY"),
        (AiProviderId::Openai, &"k".repeat(513)),
        (AiProviderId::Chatgpt, "sk-chatgpt-CANARY"),
        (AiProviderId::Ollama, "sk-ollama-CANARY"),
    ] {
        let e = IpcError::from(t.ai.key_set(p, key).unwrap_err());
        assert_eq!(e.kind, ErrorKind::Invalid, "{key:?}");
        assert!(
            !e.message.contains("CANARY") && !e.message.contains("kkkk"),
            "{}",
            e.message
        );
    }
    assert!(t.ai.key_set(AiProviderId::Gemini, &"k".repeat(512)).is_ok());
    assert_eq!(t.secrets.all().len(), 2);
    t.ai.key_clear(AiProviderId::Openrouter).unwrap();
    let st = t.ai.key_clear(AiProviderId::Anthropic).unwrap();
    assert!(!st.connected);
    assert!(t.secrets.get("anthropic").unwrap().is_none());
}

#[test]
fn api_key_never_leaves() {
    let record =
        json!({"summary": "Mara waits.", "who": ["Mara"], "where": [], "when": "", "changes": []})
            .to_string();
    let fake = Fake::start(move |r| match r.path() {
        "/v1/models" => Reply::json(
            200,
            json!({"data": [{"id": "claude-haiku-5-5", "display_name": "Claude Haiku 5.5"}]}),
        ),
        "/v1/messages" => {
            let delta = json!({"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": record}});
            Reply::stream(&format!(
                "event: message_start\ndata: {}\n\nevent: content_block_delta\ndata: {delta}\n\nevent: message_stop\ndata: {{\"type\":\"message_stop\"}}\n\n",
                json!({"type": "message_start", "message": {"usage": {"input_tokens": 10}}})
            ))
        }
        _ => Reply::text(404, ""),
    });
    let t = with_fake(&fake);
    let (_tmp, root, p) = project();
    let mut seen = String::new();
    seen += &json(&t.ai.key_set(AiProviderId::Anthropic, CANARY).unwrap());
    seen += &json(&t.ai.overview().unwrap());
    seen += &json(&t.ai.models(AiProviderId::Anthropic, true).unwrap());
    let model = AiModelRef {
        provider: AiProviderId::Anthropic,
        model: "claude-haiku-5-5".into(),
    };
    seen += &json(&t.ai.test(&model).unwrap());
    let b = book::from_project(&p, &StdFs).unwrap();
    seen += &json(
        &t.ai
            .consent_grant(
                &b.project_id,
                AiProviderId::Anthropic,
                &crate::core::ai::memory::sends(true),
                true,
            )
            .unwrap(),
    );
    let mut events = Vec::new();
    let built =
        t.ai.memory_build(
            &b,
            &root,
            &model,
            AiMemoryScope::All,
            1,
            &|| None,
            &mut |e| events.push(e),
        )
        .unwrap();
    assert_eq!(built.built, 4);
    seen += &json(&built);
    seen += &json(&events);
    seen += &json(
        &t.ai
            .memory_estimate(&b, &root, &model, AiMemoryScope::All)
            .unwrap(),
    );
    t.ai.key_set(AiProviderId::Gemini, "AIza-CANARY-gemini")
        .unwrap();
    seen += &json(&t.ai.models(AiProviderId::Gemini, true).unwrap());
    seen += &json(&IpcError::from(
        t.ai.key_set(AiProviderId::Chatgpt, CANARY).unwrap_err(),
    ));
    assert!(!seen.contains("CANARY"), "{seen}");

    assert!(!all_text(t.dir.path()).contains("CANARY"));
    assert!(!all_text(&root).contains("CANARY"));
    let log = captured();
    assert!(!log.contains("CANARY"));
    for s in &b.scenes {
        assert!(!log.contains(&s.title), "a title in the log");
        assert!(
            !log.contains(s.body.lines().next().unwrap()),
            "a body in the log"
        );
    }
    for r in fake.requests() {
        for (k, v) in &r.headers {
            if k != "x-api-key" && k != "x-goog-api-key" {
                assert!(!v.contains("CANARY"), "{k}");
            }
        }
        assert!(
            !r.target.contains("CANARY") && !String::from_utf8_lossy(&r.body).contains("CANARY")
        );
    }
    assert!(
        fake.requests()
            .iter()
            .any(|r| r.header("x-api-key") == Some(CANARY))
    );
}

#[test]
fn chatgpt_tokens_never_leave() {
    let r = rig(Scenario::default());
    let mut seen = String::new();
    seen += &json(&r.ai.signin(AiProviderId::Chatgpt, 1).unwrap());
    let model = AiModelRef {
        provider: AiProviderId::Chatgpt,
        model: "gpt-5.5".into(),
    };
    seen += &json(&r.ai.test(&model).unwrap());
    seen += &json(&r.ai.models(AiProviderId::Chatgpt, true).unwrap());
    lock(&r.ai.access).as_mut().unwrap().1 = Instant::now() + Duration::from_secs(10);
    seen += &json(&r.ai.test(&model).unwrap());
    assert_eq!(r.auth.refreshes.load(Ordering::SeqCst), 1);
    seen += &json(&r.ai.overview().unwrap());
    seen += &json(&r.ai.signout(AiProviderId::Chatgpt).unwrap());
    assert!(!seen.contains("CANARY") && !seen.contains("eyJ"), "{seen}");
    let reqs = r.fake.requests();
    let token_forms: Vec<_> = reqs
        .iter()
        .filter(|q| q.path() == "/api/accounts/oauth/token")
        .map(|q| q.form())
        .collect();
    let verifier = token_forms[0]
        .iter()
        .find(|(k, _)| k == "code_verifier")
        .unwrap()
        .1
        .clone();
    for secret in [verifier.as_str(), "eyJ", "CANARY"] {
        assert!(
            !all_text(r.dir.path()).contains(secret),
            "{secret} in a file"
        );
        assert!(!captured().contains(secret), "{secret} in the log");
    }
    for q in &reqs {
        for (k, v) in &q.headers {
            if k != "authorization" {
                assert!(!v.contains("CANARY"), "{k}");
            }
        }
        assert!(!q.target.contains("CANARY") && !q.target.contains(&verifier));
        let body = String::from_utf8_lossy(&q.body);
        let form_path = matches!(
            q.path(),
            "/api/accounts/oauth/token" | "/api/accounts/oauth/revoke"
        );
        if !form_path {
            assert!(
                !body.contains("CANARY") && !body.contains(&verifier),
                "{}",
                q.path()
            );
        }
        assert!(!body.contains("eyJ"));
    }
    for u in r.browser.urls() {
        assert!(!u.contains("CANARY") && !u.contains(&verifier));
    }
    assert!(
        r.secrets
            .get(&format!("chatgpt:{ISSUED}"))
            .unwrap()
            .is_none()
    );
}
