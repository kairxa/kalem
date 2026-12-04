use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::fake::{Fake, Reply};
use super::{TestAi, contract, with_fake};
use crate::core::ai::model::{
    AiCustomModel, AiEndpointFormat, AiEndpointInput, AiModelList, AiProviderId, AiSettingsPatch,
};
use crate::core::ai::models::{self, DEFAULT_CONTEXT};
use crate::core::ai::service::{lock, takes_key};
use crate::core::ai::settings::ChatgptSaved;

pub fn connect(t: &TestAi, p: AiProviderId) {
    if p == AiProviderId::Custom {
        let at = t.ai.settings().unwrap().ollama_endpoint;
        t.ai.settings_set(&AiSettingsPatch {
            set_endpoint: Some(AiEndpointInput {
                name: "Studio server".into(),
                base_url: format!("{at}/v1"),
                format: AiEndpointFormat::OpenaiChat,
            }),
            ..Default::default()
        })
        .unwrap();
    }
    if takes_key(p) {
        t.ai.key_set(p, "sk-models-test").unwrap();
    } else if p == AiProviderId::Chatgpt {
        t.ai.edit_settings(|f| {
            f.chatgpt = Some(ChatgptSaved {
                client_id: "app_test".into(),
                sub: Some("user-1".into()),
                account: Some("mara@example.org".into()),
                plan_usage: Some(true),
            });
            Ok(())
        })
        .unwrap();
        *lock(&t.ai.access) = Some(("at-test".into(), Instant::now() + Duration::from_secs(3600)));
    }
}

#[test]
fn contract_lists() {
    let table = contract();
    let rows = table["models"].as_array().unwrap();
    assert!(rows.len() >= 8);
    for row in rows {
        let p: AiProviderId = serde_json::from_value(row["provider"].clone()).unwrap();
        let (status, payload) = (
            row["status"].as_u64().unwrap() as u16,
            row["payload"].clone(),
        );
        let fake = Fake::start(move |_| Reply::json(status, payload.clone()));
        let t = with_fake(&fake);
        t.ai.settings_set(&AiSettingsPatch {
            ollama_endpoint: Some(fake.url.clone()),
            ..Default::default()
        })
        .unwrap();
        connect(&t, p);
        for c in row["custom"].as_array().unwrap() {
            let c: AiCustomModel = serde_json::from_value(c.clone()).unwrap();
            t.ai.settings_set(&AiSettingsPatch {
                add_custom: Some(c),
                ..Default::default()
            })
            .unwrap();
        }
        let got = t.ai.models(p, false).unwrap();
        let want: AiModelList = serde_json::from_value(row["expect"].clone()).unwrap();
        assert_eq!(got, want, "{}", row["name"]);
        assert_eq!(fake.count(), 1, "{}", row["name"]);
    }
}

#[test]
fn list_requests() {
    for p in crate::core::ai::service::ALL_PROVIDERS {
        let fake = Fake::start(|_| Reply::json(200, json!({"data": [], "models": []})));
        let t = with_fake(&fake);
        t.ai.settings_set(&AiSettingsPatch {
            ollama_endpoint: Some(fake.url.clone()),
            ..Default::default()
        })
        .unwrap();
        connect(&t, p);
        t.ai.models(p, true).unwrap();
        let r = &fake.requests()[0];
        assert_eq!(r.method, "GET");
        let (target, auth) = match p {
            AiProviderId::Anthropic => ("/v1/models", ("x-api-key", "sk-models-test")),
            AiProviderId::Openai => ("/v1/models", ("authorization", "Bearer sk-models-test")),
            AiProviderId::Chatgpt => ("/v1/models", ("authorization", "Bearer at-test")),
            AiProviderId::Gemini => (
                "/v1beta/models?pageSize=1000",
                ("x-goog-api-key", "sk-models-test"),
            ),
            AiProviderId::Openrouter => {
                ("/api/v1/models", ("authorization", "Bearer sk-models-test"))
            }
            AiProviderId::Ollama => ("/api/tags", ("x-none", "")),
            AiProviderId::Custom => ("/v1/models", ("authorization", "Bearer sk-models-test")),
        };
        assert_eq!(r.target, target, "{p:?}");
        if p != AiProviderId::Ollama {
            assert_eq!(r.header(auth.0), Some(auth.1), "{p:?}");
        }
        assert!(r.body.is_empty());
    }
}

#[test]
fn cached_until_refresh() {
    let fake =
        Fake::start(|_| Reply::json(200, json!({"data": [{"id": "gpt-5", "object": "model"}]})));
    let t = with_fake(&fake);
    connect(&t, AiProviderId::Openai);
    let first = t.ai.models(AiProviderId::Openai, false).unwrap();
    let again = t.ai.models(AiProviderId::Openai, false).unwrap();
    assert_eq!(first, again);
    assert_eq!(fake.count(), 1);
    t.ai.models(AiProviderId::Openai, true).unwrap();
    assert_eq!(fake.count(), 2);
    t.ai.settings_set(&AiSettingsPatch {
        add_custom: Some(AiCustomModel {
            provider: AiProviderId::Openai,
            id: "ft:gpt-5:me".into(),
            context: Some(64_000),
        }),
        ..Default::default()
    })
    .unwrap();
    let l = t.ai.models(AiProviderId::Openai, false).unwrap();
    assert_eq!(l.models.last().unwrap().id, "ft:gpt-5:me");
    assert_eq!(fake.count(), 2);
    t.ai.key_set(AiProviderId::Openai, "sk-another").unwrap();
    t.ai.models(AiProviderId::Openai, false).unwrap();
    assert_eq!(fake.count(), 3);
}

#[test]
fn no_key_gives_catalogue() {
    let fake = Fake::start(|_| Reply::json(200, Value::Null));
    let t = with_fake(&fake);
    let l = t.ai.models(AiProviderId::Gemini, false).unwrap();
    assert_eq!(
        l.failure,
        Some(crate::core::ai::model::AiFailure::NoCredentials)
    );
    assert_eq!(l.models, models::catalogue_list(AiProviderId::Gemini));
    assert_eq!(fake.count(), 0);
}

#[test]
fn context_rule() {
    use AiProviderId::*;
    let custom = vec![AiCustomModel {
        provider: Ollama,
        id: "mine".into(),
        context: Some(8_192),
    }];
    assert_eq!(
        models::context_of(Anthropic, "claude-opus-5-5", Some(5), &[]),
        5
    );
    assert_eq!(
        models::context_of(Anthropic, "claude-opus-5-5", None, &[]),
        1_000_000
    );
    assert_eq!(
        models::context_of(Openai, "gpt-5.5-pro", None, &[]),
        400_000
    );
    assert_eq!(models::context_of(Ollama, "mine", None, &custom), 8_192);
    assert_eq!(
        models::context_of(Ollama, "unknown:1b", None, &custom),
        DEFAULT_CONTEXT
    );
    assert_eq!(
        models::price(Anthropic, "claude-haiku-4-5"),
        Some((1.0, 5.0))
    );
    assert_eq!(models::price(Chatgpt, "gpt-5.5"), None);
    for r in models::catalogue() {
        assert!(r.id.is_some() != r.prefix.is_some(), "{r:?}");
        assert!(r.context >= 8_192, "{r:?}");
    }
}
