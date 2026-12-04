use serde_json::json;

use super::fake::{Fake, Reply};
use super::{FakeBrowser, contract, test_ai, with_fake};
use crate::core::IpcError;
use crate::core::ai::book::{Book, Scene};
use crate::core::ai::model::*;
use crate::core::ai::secrets::service;
use crate::core::ai::settings::{self, is_loopback, parse_endpoint};
use crate::core::error::ErrorKind;

fn one_scene_book() -> Book {
    Book {
        project_id: "p3x8c1qe".into(),
        title: "Bintang Jatuh".into(),
        scenes: vec![Scene {
            id: "k7f3q2xd".into(),
            title: "Stasiun Gambir".into(),
            body: "Hujan mengguyur atap peron.\n".into(),
            ..Default::default()
        }],
        known_ids: ["k7f3q2xd".to_string()].into_iter().collect(),
        ..Default::default()
    }
}

#[test]
fn consent_table() {
    let table = contract();
    for row in table["consent"].as_array().unwrap() {
        let t = test_ai(
            super::fake::Fake::start(|_| Reply::text(200, "")).net(),
            FakeBrowser::idle(),
        );
        let p: AiProviderId = serde_json::from_value(row["provider"].clone()).unwrap();
        if let Some(e) = row["endpoint"].as_str() {
            t.ai.settings_set(&AiSettingsPatch {
                ollama_endpoint: Some(e.into()),
                ..Default::default()
            })
            .unwrap();
        }
        let cloud = row["cloud"].as_bool().unwrap();
        assert_eq!(t.ai.status(p).unwrap().cloud, cloud, "{row}");
        let c = t.ai.consent("p3x8c1qe", p).unwrap();
        assert_eq!(c.needed, cloud, "{row}");
        let g =
            t.ai.consent_grant("p3x8c1qe", p, &crate::core::ai::memory::sends(true), true)
                .unwrap();
        assert!(!g.needed);
        assert_eq!(g.granted.contains(&p), cloud, "{row}");
    }
}

#[test]
fn ollama_moved_asks_again() {
    let t = test_ai(
        super::fake::Fake::start(|_| Reply::text(200, "")).net(),
        FakeBrowser::idle(),
    );
    let at = |e: &str| {
        t.ai.settings_set(&AiSettingsPatch {
            ollama_endpoint: Some(e.into()),
            ..Default::default()
        })
        .unwrap();
    };
    let grant = || {
        t.ai.consent_grant(
            "p3x8c1qe",
            AiProviderId::Ollama,
            &crate::core::ai::memory::sends(true),
            true,
        )
        .unwrap();
    };
    let needed = || {
        t.ai.consent("p3x8c1qe", AiProviderId::Ollama)
            .unwrap()
            .needed
    };
    at("https://gpu.example.org:11434");
    grant();
    t.ai.consent_grant(
        "p3x8c1qe",
        AiProviderId::Anthropic,
        &crate::core::ai::memory::sends(true),
        true,
    )
    .unwrap();
    assert!(!needed());
    at(" https://GPU.example.org:11434/ ");
    assert!(!needed());
    at("https://other.example.org:11434");
    assert!(needed());
    grant();
    at("https://other.example.org:11435");
    assert!(needed());
    assert!(
        !t.ai
            .consent("p3x8c1qe", AiProviderId::Anthropic)
            .unwrap()
            .needed
    );
}

#[test]
fn endpoints() {
    assert_eq!(
        parse_endpoint(" http://127.0.0.1:11434/ ").unwrap(),
        "http://127.0.0.1:11434"
    );
    assert_eq!(
        parse_endpoint("https://ollama.example.org").unwrap(),
        "https://ollama.example.org"
    );
    assert_eq!(
        parse_endpoint("http://[::1]:11434").unwrap(),
        "http://[::1]:11434"
    );
    for bad in [
        "http://host/path",
        "http://host:1/api",
        "http://host?x=1",
        "http://host#f",
        "http://user:pw@host",
        "http://user@host",
        "ftp://host",
        "localhost:11434",
        "",
        "not a url",
    ] {
        let e = parse_endpoint(bad).unwrap_err();
        assert_eq!(IpcError::from(e).kind, ErrorKind::Invalid, "{bad}");
    }
    assert!(is_loopback("http://localhost:11434"));
    assert!(is_loopback("http://[::1]:11434"));
    assert!(!is_loopback("http://192.168.1.20:11434"));
    let fake = Fake::start(|_| Reply::text(200, ""));
    let t = with_fake(&fake);
    let e =
        t.ai.settings_set(&AiSettingsPatch {
            ollama_endpoint: Some("http://host/path".into()),
            ..Default::default()
        })
        .unwrap_err();
    assert_eq!(IpcError::from(e).kind, ErrorKind::Invalid);
    assert_eq!(
        t.ai.settings().unwrap().ollama_endpoint,
        settings::DEFAULT_OLLAMA
    );
    let e =
        t.ai.settings_set(&AiSettingsPatch {
            add_custom: Some(AiCustomModel {
                provider: AiProviderId::Ollama,
                id: "  ".into(),
                context: None,
            }),
            ..Default::default()
        })
        .unwrap_err();
    assert_eq!(IpcError::from(e).kind, ErrorKind::Invalid);
}

#[test]
fn ai_json_round_trip() {
    let fake = Fake::start(|_| Reply::text(200, ""));
    let t = with_fake(&fake);
    let canary = "sk-ant-CANARY-settings-0042";
    t.ai.key_set(AiProviderId::Anthropic, canary).unwrap();
    let model = AiModelRef {
        provider: AiProviderId::Anthropic,
        model: "claude-haiku-5-5".into(),
    };
    let o =
        t.ai.settings_set(&AiSettingsPatch {
            model: Some(model.clone()),
            ollama_endpoint: Some("http://localhost:11434".into()),
            keep_fresh: Some(true),
            add_custom: Some(AiCustomModel {
                provider: AiProviderId::Ollama,
                id: " mine ".into(),
                context: Some(8192),
            }),
            remove_custom: None,
            openrouter: None,
            set_endpoint: None,
            remove_endpoint: None,
        })
        .unwrap();
    assert_eq!(o.model, Some(model.clone()));
    assert!(o.keep_fresh);
    assert_eq!(o.custom[0].id, "mine");
    assert_eq!(o.providers.len(), 7);
    let ids: Vec<_> = o.providers.iter().map(|p| p.id).collect();
    assert_eq!(ids, crate::core::ai::service::ALL_PROVIDERS);
    assert!(o.providers[0].connected);
    t.ai.consent_grant(
        "p1",
        AiProviderId::Anthropic,
        &crate::core::ai::memory::sends(true),
        true,
    )
    .unwrap();

    let file = t.ai.settings().unwrap();
    let text = std::fs::read_to_string(settings::path(&t.ai.dir)).unwrap();
    assert!(text.ends_with('\n'));
    let back: settings::AiFile = serde_json::from_str(&text).unwrap();
    assert_eq!(back, file);
    assert_eq!(back.v, 1);
    assert_eq!(back.host_id.len(), 32);
    assert!(!text.contains(canary));
    assert!(!super::all_text(t.dir.path()).contains(canary));
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    let mut keys: Vec<_> = v.as_object().unwrap().keys().cloned().collect();
    keys.sort();
    assert_eq!(
        keys,
        [
            "chatgpt",
            "consent_sends",
            "consents",
            "custom",
            "host_id",
            "keep_fresh",
            "model",
            "ollama_endpoint",
            "v"
        ]
    );
    let again = t.ai.settings().unwrap();
    assert_eq!(again.host_id, file.host_id);
    let o =
        t.ai.settings_set(&AiSettingsPatch {
            remove_custom: Some(AiModelRef {
                provider: AiProviderId::Ollama,
                model: "mine".into(),
            }),
            ..Default::default()
        })
        .unwrap();
    assert!(o.custom.is_empty());
    std::fs::write(settings::path(&t.ai.dir), b"{ not json").unwrap();
    assert!(t.ai.overview().unwrap().model.is_none());
    let aside: Vec<_> = std::fs::read_dir(&t.ai.dir)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("ai.json.bad-"))
        .collect();
    assert_eq!(aside.len(), 1);
    assert_eq!(std::fs::read(aside[0].path()).unwrap(), b"{ not json");
}

#[test]
fn ai_json_from_a_later_version_keeps_what_it_can() {
    let fake = Fake::start(|_| Reply::text(200, ""));
    let t = with_fake(&fake);
    let host = "0123456789abcdef0123456789abcdef";
    let later = json!({
        "v": 1,
        "host_id": host,
        "model": {"provider": "xai", "model": "grok-9"},
        "ollama_endpoint": "http://127.0.0.1:11434",
        "keep_fresh": true,
        "custom": [
            {"provider": "xai", "id": "grok-9", "context": null},
            {"provider": "ollama", "id": "mine", "context": 8192}
        ],
        "consents": {"p1": ["xai", "anthropic"], "p2": ["xai"]},
        "chatgpt": {"client_id": "oaiapp_123", "sub": "user-1", "account": "a@b.c", "plan_usage": true},
        "agents": {"enabled": true}
    });
    std::fs::create_dir_all(&t.ai.dir).unwrap();
    std::fs::write(settings::path(&t.ai.dir), later.to_string()).unwrap();
    let file = t.ai.settings().unwrap();
    assert_eq!(file.host_id, host);
    assert_eq!(file.model, None);
    assert!(file.keep_fresh);
    assert_eq!(file.custom.len(), 1);
    assert_eq!(file.custom[0].id, "mine");
    assert_eq!(
        file.consents.get("p1").unwrap(),
        &vec![AiProviderId::Anthropic]
    );
    assert!(!file.consents.contains_key("p2"));
    assert_eq!(file.chatgpt.as_ref().unwrap().client_id, "oaiapp_123");
    t.ai.consent_grant(
        "p3",
        AiProviderId::Gemini,
        &crate::core::ai::memory::sends(true),
        true,
    )
    .unwrap();
    let text = std::fs::read_to_string(settings::path(&t.ai.dir)).unwrap();
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["agents"], json!({"enabled": true}));
    assert_eq!(v["host_id"], json!(host));
    let names: Vec<String> = std::fs::read_dir(&t.ai.dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["ai.json"]);
}

#[test]
fn consent_per_project() {
    let fake = Fake::start(|_| Reply::text(200, ""));
    let t = with_fake(&fake);
    let a = AiProviderId::Anthropic;
    assert!(t.ai.consent("p1", a).unwrap().needed);
    let g =
        t.ai.consent_grant("p1", a, &crate::core::ai::memory::sends(true), true)
            .unwrap();
    assert_eq!(
        g,
        AiConsent {
            provider: a,
            needed: false,
            granted: vec![a]
        }
    );
    t.ai.consent_grant(
        "p1",
        AiProviderId::Gemini,
        &crate::core::ai::memory::sends(true),
        true,
    )
    .unwrap();
    assert!(t.ai.consent("p2", a).unwrap().needed);
    assert_eq!(
        t.ai.consent("p2", a).unwrap().granted,
        Vec::<AiProviderId>::new()
    );
    let r = t.ai.consent_revoke("p1", a).unwrap();
    assert!(r.needed);
    assert_eq!(r.granted, vec![AiProviderId::Gemini]);
    assert_eq!(t.ai.settings().unwrap().consents.len(), 1);
}

#[test]
fn build_without_consent_sends_nothing() {
    let fake = Fake::start(|_| Reply::json(200, json!({})));
    let t = with_fake(&fake);
    t.ai.key_set(AiProviderId::Anthropic, "sk-x").unwrap();
    let root = tempfile::tempdir().unwrap();
    let book = one_scene_book();
    let model = AiModelRef {
        provider: AiProviderId::Anthropic,
        model: "claude-haiku-5-5".into(),
    };
    let mut events = Vec::new();
    let out =
        t.ai.memory_build(
            &book,
            root.path(),
            &model,
            AiMemoryScope::All,
            1,
            &|| None,
            &mut |p| events.push(p),
        )
        .unwrap();
    assert_eq!(out.stopped, Some(AiFailure::ConsentRequired));
    assert_eq!(out.built, 0);
    assert_eq!(fake.count(), 0);
    assert!(events.is_empty());
    assert!(!root.path().join(".kalem/ai").exists());
    let est =
        t.ai.memory_estimate(&book, root.path(), &model, AiMemoryScope::All)
            .unwrap();
    assert!(est.consent_needed && est.cloud);
    assert_eq!(fake.count(), 0);

    let ollama = AiModelRef {
        provider: AiProviderId::Ollama,
        model: "llama3.2".into(),
    };
    let c =
        t.ai.consent(&book.project_id, AiProviderId::Ollama)
            .unwrap();
    assert!(!c.needed);
    let est =
        t.ai.memory_estimate(&book, root.path(), &ollama, AiMemoryScope::All)
            .unwrap();
    assert!(!est.consent_needed && !est.cloud);
}

#[test]
fn profiles_are_separate() {
    assert_eq!(service(None), "kalem-ai");
    assert_eq!(service(Some("dev")), "kalem-ai-dev");
    use crate::core::ai::secrets::service_for;
    assert_eq!(service_for("ink.kalem", None), "kalem-ai");
    assert_eq!(service_for("ink.kalem", Some("dev")), "kalem-ai-dev");
    assert_eq!(
        service_for("ink.kalem.updatetest", None),
        "kalem-ai-updatetest"
    );
    assert_eq!(
        service_for("ink.kalem.updatetest", Some("dev")),
        "kalem-ai-updatetest-dev"
    );
    let fake = Fake::start(|_| Reply::text(200, ""));
    let a = with_fake(&fake);
    let b = with_fake(&fake);
    a.ai.settings_set(&AiSettingsPatch {
        keep_fresh: Some(true),
        ..Default::default()
    })
    .unwrap();
    assert!(!b.ai.overview().unwrap().keep_fresh);
    assert_ne!(
        a.ai.settings().unwrap().host_id,
        b.ai.settings().unwrap().host_id
    );
}

#[test]
fn consent_sends_reads_leniently_and_survives_a_downgrade() {
    let raw = json!({
        "v": 1,
        "host_id": "0123456789abcdef0123456789abcdef",
        "consents": {"p1": ["anthropic"]},
        "consent_sends": {
            "p1": {"anthropic": ["scene_text", "voice_notes", "synopses"], "xai": ["scene_text"]},
            "p2": "not a map"
        }
    });
    let f = settings::parse(raw.to_string().as_bytes()).unwrap();
    let p1 = &f.consent_sends["p1"];
    assert_eq!(p1.len(), 1);
    assert_eq!(
        p1[&AiProviderId::Anthropic],
        [AiSend::SceneText, AiSend::Synopses]
    );
    assert!(f.consent_sends["p2"].is_empty());
    #[derive(serde::Deserialize, serde::Serialize)]
    struct M9a {
        consents: std::collections::BTreeMap<String, Vec<AiProviderId>>,
        #[serde(flatten)]
        extra: std::collections::BTreeMap<String, serde_json::Value>,
    }
    let old: M9a = serde_json::from_value(raw.clone()).unwrap();
    let back = serde_json::to_value(&old).unwrap();
    assert_eq!(back["consent_sends"], raw["consent_sends"]);
    let f = settings::AiFile::default();
    let text = serde_json::to_string(&f).unwrap();
    assert!(!text.contains("consent_sends"));
}

#[test]
fn a_revoke_in_an_older_build_is_honoured() {
    use crate::core::ai::service::Ai;
    let granted = json!({
        "v": 1,
        "host_id": "0123456789abcdef0123456789abcdef",
        "consents": {"p1": ["anthropic"]},
        "consent_sends": {"p1": {"anthropic": ["scene_titles", "scene_text"]}}
    });
    let f = settings::parse(granted.to_string().as_bytes()).unwrap();
    let sends = [AiSend::SceneTitles, AiSend::SceneText];
    assert!(Ai::missing("p1", AiProviderId::Anthropic, &f, false, &sends).is_empty());
    let mut revoked = granted.clone();
    revoked["consents"] = json!({"p1": []});
    let f = settings::parse(revoked.to_string().as_bytes()).unwrap();
    assert!(Ai::covered("p1", AiProviderId::Anthropic, &f, false).is_empty());
    assert_eq!(
        Ai::missing("p1", AiProviderId::Anthropic, &f, false, &sends),
        sends
    );
}
