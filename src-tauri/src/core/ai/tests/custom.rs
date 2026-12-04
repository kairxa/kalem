use std::sync::atomic::AtomicBool;

use serde_json::{Value, json};

use super::fake::{Fake, Reply};
use super::{TestAi, contract, stream, with_fake};
use crate::core::ai::endpoint::{self, EndpointSpec};
use crate::core::ai::engine::{Engine, HttpEngine, Request, local_limits};
use crate::core::ai::failures::{self, Fail};
use crate::core::ai::http::{Net, direct_for};
use crate::core::ai::model::*;
use crate::core::ai::models;
use crate::core::ai::reasoning::{Facts, Think};
use crate::core::ai::secrets::SecretStore;

const TEXT: &str = "Hello, Mara — the ferry waits. 灯籠";
const KEY: &str = "sk-custom-CANARY-0040";

fn req() -> Request {
    Request {
        model: "local-model".into(),
        instructions: "INSTR".into(),
        shared: Some("e1\tcharacter\tMara\tM\n".into()),
        input: "Scene id: s1\nTitle: T\n\nBody".into(),
        max_output: 600,
        think: Think::Least,
    }
}

fn spec(base: &str, format: AiEndpointFormat) -> EndpointSpec {
    EndpointSpec {
        id: "0a1b2c3d".into(),
        api: endpoint::api_base(format, base),
        format,
        local: crate::core::ai::settings::is_loopback(base),
    }
}

fn engine<'a>(net: &'a Net, base: &str, format: AiEndpointFormat, key: &str) -> HttpEngine<'a> {
    let key = key.to_string();
    HttpEngine {
        net,
        provider: AiProviderId::Custom,
        cred: Box::new(move || Ok(key.clone())),
        endpoint: String::new(),
        num_ctx: 0,
        facts: Facts::default(),
        context: 131_072,
        memo: None,
        route: None,
        custom: Some(spec(base, format)),
    }
}

fn run(fake: &Fake, path: &str, format: AiEndpointFormat, key: &str) -> Result<String, Fail> {
    let net = fake.net();
    let e = engine(&net, &format!("{}{path}", fake.url), format, key);
    e.complete(&req(), &AtomicBool::new(false)).map(|r| r.text)
}

#[test]
fn urls_table() {
    let table = contract();
    let rows = table["custom_urls"]["rows"].as_array().unwrap();
    assert!(rows.len() >= 20);
    for row in rows {
        let typed = row["typed"].as_str().unwrap();
        let got = endpoint::parse_base_url(typed).ok();
        assert_eq!(got.as_deref(), row["stored"].as_str(), "{typed:?}");
        let Some(stored) = got else { continue };
        let format = endpoint::format_of(row["format"].as_str().unwrap()).unwrap();
        let api = endpoint::api_base(format, &stored);
        assert_eq!(api, row["api"].as_str().unwrap(), "{typed}");
        assert_eq!(
            endpoint::request_url(format, &api),
            row["request"].as_str().unwrap()
        );
        assert_eq!(
            endpoint::list_url(format, &api),
            row["list"].as_str().unwrap()
        );
        assert_eq!(endpoint::parse_base_url(&stored).unwrap(), stored);
    }
}

#[test]
fn names() {
    assert_eq!(
        endpoint::parse_name("  Studio server ").unwrap(),
        "Studio server"
    );
    assert_eq!(endpoint::parse_name("サーバー").unwrap(), "サーバー");
    assert!(endpoint::parse_name("x".repeat(40).as_str()).is_ok());
    for bad in [
        "",
        "   ",
        "a\nb",
        "a\u{7}b",
        "evil\u{202E}lmth.example",
        "zero\u{200B}width",
    ] {
        assert!(endpoint::parse_name(bad).is_err(), "{bad:?}");
    }
    assert!(endpoint::parse_name(&"x".repeat(41)).is_err());
}

#[test]
fn origins_and_the_loopback_rules() {
    let o = |u: &str| endpoint::origin(u).unwrap();
    assert_eq!(
        o("https://api.example.org"),
        o("https://API.example.org:443/v1")
    );
    assert_ne!(o("https://api.example.org"), o("http://api.example.org"));
    assert_ne!(o("http://127.0.0.1:1234"), o("http://127.0.0.1:1235"));
    for u in [
        "http://127.0.0.1:1234/v1",
        "http://localhost:8080",
        "http://[::1]:11434/v1",
    ] {
        assert!(direct_for(u), "{u}");
        assert!(local_limits(
            AiProviderId::Custom,
            Some(&spec(u, AiEndpointFormat::OpenaiChat))
        ));
    }
    for u in [
        "http://127.0.0.2:1234",
        "http://0.0.0.0:1234",
        "https://llm.example.org/v1",
        "http://localhost.:80",
    ] {
        assert!(!direct_for(u), "{u}");
        assert!(!local_limits(
            AiProviderId::Custom,
            Some(&spec(u, AiEndpointFormat::OpenaiChat))
        ));
    }
    assert!(local_limits(AiProviderId::Ollama, None));
    assert!(!local_limits(AiProviderId::Openai, None));
}

#[test]
fn streams_assemble() {
    for (fixture, format) in [
        ("custom_openai", AiEndpointFormat::OpenaiChat),
        ("custom_anthropic", AiEndpointFormat::AnthropicMessages),
    ] {
        for crlf in [false, true] {
            let text = stream(fixture, crlf);
            let fake = Fake::start(move |_| Reply::stream(&text));
            let net = fake.net();
            let e = engine(&net, &fake.url, format, KEY);
            let r = e.complete(&req(), &AtomicBool::new(false)).unwrap();
            assert_eq!(r.text, TEXT, "{fixture} crlf {crlf}");
            assert_eq!(r.tokens.input, 2030, "{fixture}");
            assert_eq!(r.tokens.output, 9, "{fixture}");
            assert!(!r.text.contains("greets"), "reasoning is dropped");
        }
    }
}

#[test]
fn exact_requests() {
    let text = stream("custom_openai", false);
    let fake = Fake::start(move |_| Reply::stream(&text));
    run(&fake, "/v1", AiEndpointFormat::OpenaiChat, KEY).unwrap();
    let r = &fake.requests()[0];
    assert_eq!(r.target, "/v1/chat/completions");
    assert_eq!(
        r.header("authorization"),
        Some(format!("Bearer {KEY}").as_str())
    );
    assert!(r.header("x-api-key").is_none() && r.header("x-title").is_none());
    assert_eq!(
        r.json(),
        json!({
            "model": "local-model",
            "messages": [
                {"role": "system", "content": "INSTR"},
                {"role": "user", "content": "e1\tcharacter\tMara\tM\n\n\nScene id: s1\nTitle: T\n\nBody"},
            ],
            "max_tokens": 16_600,
            "stream": true,
        })
    );

    let text = stream("custom_anthropic", false);
    let fake = Fake::start(move |_| Reply::stream(&text));
    run(
        &fake,
        "/anthropic",
        AiEndpointFormat::AnthropicMessages,
        KEY,
    )
    .unwrap();
    let r = &fake.requests()[0];
    assert_eq!(r.target, "/anthropic/v1/messages");
    assert_eq!(r.header("x-api-key"), Some(KEY));
    assert_eq!(
        r.header("authorization"),
        Some(format!("Bearer {KEY}").as_str())
    );
    assert_eq!(r.header("anthropic-version"), Some("2023-06-01"));
    let body = r.json();
    assert_eq!(body["max_tokens"], 16_600);
    assert!(body.get("output_config").is_none(), "no reasoning field");
    assert_eq!(
        body["system"][1]["cache_control"],
        json!({"type": "ephemeral"})
    );
}

#[test]
fn no_key_no_header() {
    for (fixture, format) in [
        ("custom_openai", AiEndpointFormat::OpenaiChat),
        ("custom_anthropic", AiEndpointFormat::AnthropicMessages),
    ] {
        let text = stream(fixture, false);
        let fake = Fake::start(move |_| Reply::stream(&text));
        run(&fake, "", format, "").unwrap();
        let r = &fake.requests()[0];
        assert!(
            r.header("authorization").is_none() && r.header("x-api-key").is_none(),
            "{fixture}"
        );
    }
}

#[test]
fn a_whole_json_answer() {
    let fake = Fake::start(|_| {
        Reply::json(
            200,
            json!({
                "choices": [{"message": {"role": "assistant", "content": [
                    {"type": "text", "text": "Hello, Mara"}, {"type": "text", "text": " — the ferry waits. 灯籠"}
                ]}, "finish_reason": "stop"}],
                "usage": {"prompt_tokens": 5, "completion_tokens": 9}
            }),
        )
    });
    assert_eq!(
        run(&fake, "/v1", AiEndpointFormat::OpenaiChat, KEY).unwrap(),
        TEXT
    );
    let fake = Fake::start(|_| {
        Reply::json(
            200,
            json!({
                "content": [{"type": "thinking", "thinking": "hm"}, {"type": "text", "text": TEXT}],
                "stop_reason": "end_turn", "usage": {"input_tokens": 5, "output_tokens": 9}
            }),
        )
    });
    assert_eq!(
        run(&fake, "", AiEndpointFormat::AnthropicMessages, KEY).unwrap(),
        TEXT
    );
}

#[test]
fn think_tags_are_cut() {
    let body = |t: &str| {
        format!(
            "data: {}\n\ndata: [DONE]\n\n",
            json!({"choices": [{"delta": {"content": t}, "finish_reason": "stop"}]})
        )
    };
    for t in [
        "<think>plan</think>\n\nAnswer.",
        "plan, more plan</think>Answer.",
    ] {
        let s = body(t);
        let fake = Fake::start(move |_| Reply::stream(&s));
        assert_eq!(
            run(&fake, "/v1", AiEndpointFormat::OpenaiChat, "").unwrap(),
            "Answer.",
            "{t}"
        );
    }
}

#[test]
fn cloudflare_shaped_stream() {
    let chunk = |delta: Value, fin: Option<&str>| {
        format!(
            "data: {}\n\n",
            json!({"object": "chat.completion.chunk",
                "choices": [{"index": 0, "delta": delta, "finish_reason": fin}]})
        )
    };
    let mut s = chunk(json!({}), Some("stop"));
    for c in [
        "Okay, the user asks.",
        "\n\n",
        "It is Paris.",
        "\n",
        "</think>",
        "\n\n",
        "Paris, ",
    ] {
        s.push_str(&chunk(json!({"content": c}), None));
    }
    for n in [1, 0, 0] {
        s.push_str(&chunk(json!({"content": n}), None));
    }
    s.push_str(&chunk(json!({"content": "% sure."}), None));
    s.push_str(&chunk(json!({}), Some("stop")));
    s.push_str("data: [DONE]\n\n");
    let fake = Fake::start(move |_| Reply::stream(&s));
    assert_eq!(
        run(&fake, "/v1", AiEndpointFormat::OpenaiChat, "").unwrap(),
        "Paris, 100% sure."
    );
}

fn big(text: &str) -> Reply {
    Reply::Stream {
        status: 200,
        headers: vec![("content-type".into(), "text/event-stream".into())],
        chunks: text
            .as_bytes()
            .chunks(256 * 1024)
            .map(<[u8]>::to_vec)
            .collect(),
        pause: std::time::Duration::ZERO,
    }
}

#[test]
fn caps() {
    let line = format!(
        "data: {}\n\n",
        json!({"choices": [{"delta": {"content": "x".repeat(2 * 1024 * 1024)}}]})
    );
    let fake = Fake::start(move |_| big(&line));
    let f = run(&fake, "/v1", AiEndpointFormat::OpenaiChat, "").unwrap_err();
    assert_eq!(f.failure, AiFailure::BadResponse);
    assert_eq!(f.detail.as_deref(), Some("the answer is too large"));
    let chunk = format!(
        "data: {}\n\n",
        json!({"choices": [{"delta": {"content": "y".repeat(512 * 1024)}}]})
    );
    let many = chunk.repeat(36);
    let fake = Fake::start(move |_| big(&many));
    let f = run(&fake, "/v1", AiEndpointFormat::OpenaiChat, "").unwrap_err();
    assert_eq!(f.failure, AiFailure::BadResponse);
}

#[test]
fn failures_of_an_address() {
    let f = |status: u16, body: &str| {
        failures::from_http(AiProviderId::Custom, status, body.as_bytes()).failure
    };
    use AiFailure::*;
    assert_eq!(f(404, r#"{"detail":"Not Found"}"#), EndpointNotFound);
    assert_eq!(
        f(404, "<html><body>Not Found</body></html>"),
        EndpointNotFound
    );
    assert_eq!(f(404, ""), EndpointNotFound);
    assert_eq!(f(405, ""), EndpointNotFound);
    assert_eq!(f(301, ""), EndpointNotFound);
    assert_eq!(f(308, ""), EndpointNotFound);
    assert_eq!(
        f(
            404,
            r#"{"error":{"message":"The model `x` does not exist.","type":"NotFoundError"}}"#
        ),
        ModelNotFound
    );
    assert_eq!(
        f(404, r#"{"error":{"message":"model 'x' not found"}}"#),
        ModelNotFound
    );
    assert_eq!(
        f(
            404,
            r#"{"error":"model \"x\" not found, try pulling it first"}"#
        ),
        ModelNotFound
    );
    assert_eq!(
        f(
            400,
            r#"{"error":{"code":400,"message":"the request exceeds the available context size","type":"exceed_context_size_error"}}"#
        ),
        ContextTooLong
    );
    assert_eq!(
        f(
            400,
            r#"{"error":{"message":"This model's maximum context length is 8192 tokens"}}"#
        ),
        ContextTooLong
    );
    assert_eq!(
        f(
            401,
            r#"{"error":{"message":"Authentication Error","type":"auth_error","code":"401"}}"#
        ),
        AuthFailed
    );
    assert_eq!(f(503, "Service Unavailable"), Unavailable);
    assert_eq!(
        failures::from_http(AiProviderId::Openai, 404, br#"{"detail":"Not Found"}"#).failure,
        ModelNotFound
    );
    assert!(failures::stops_build(EndpointNotFound));
}

#[test]
fn only_code_like_words_reach_detail() {
    let body = br#"{"error":{"type":"The prompt was: Mara waits at Gambir","message":"x"}}"#;
    let f = failures::from_http(AiProviderId::Custom, 400, body);
    assert_eq!(f.detail.as_deref(), Some("HTTP 400"));
    let ev =
        failures::from_event(&json!({"error": {"code": "Mara waits at Gambir for the train"}}));
    assert_eq!(ev.detail, None);
    let ok = failures::from_event(&json!({"error": {"code": "rate_limit_exceeded"}}));
    assert_eq!(ok.detail.as_deref(), Some("rate_limit_exceeded"));
}

#[test]
fn a_null_error_is_no_error() {
    let s = format!(
        "data: {}\n\ndata: [DONE]\n\n",
        json!({"choices": [{"delta": {"content": "Fine."}, "finish_reason": "stop"}], "error": null})
    );
    let fake = Fake::start(move |_| Reply::stream(&s));
    assert_eq!(
        run(&fake, "/v1", AiEndpointFormat::OpenaiChat, "").unwrap(),
        "Fine."
    );
}

fn set(t: &TestAi, name: &str, base: &str, format: AiEndpointFormat) -> AiOverview {
    t.ai.settings_set(&AiSettingsPatch {
        set_endpoint: Some(AiEndpointInput {
            name: name.into(),
            base_url: base.into(),
            format,
        }),
        ..Default::default()
    })
    .unwrap()
}

fn row(o: &AiOverview) -> AiProviderStatus {
    o.providers
        .iter()
        .find(|p| p.id == AiProviderId::Custom)
        .unwrap()
        .clone()
}

fn saved_id(t: &TestAi) -> String {
    t.ai.settings().unwrap().endpoint().unwrap().id.clone()
}

const PROJECT: &str = "p-0040";

fn grant(t: &TestAi) {
    t.ai.consent_grant(PROJECT, AiProviderId::Custom, &[AiSend::SceneText], false)
        .unwrap();
}

#[test]
fn the_key_lives_in_the_keychain() {
    let fake = Fake::start(|_| Reply::text(200, ""));
    let t = with_fake(&fake);
    assert!(matches!(
        t.ai.key_set(AiProviderId::Custom, KEY),
        Err(crate::core::Error::Invalid(_))
    ));
    let o = set(
        &t,
        "Studio server",
        "https://llm.example.org/v1",
        AiEndpointFormat::OpenaiChat,
    );
    let r = row(&o);
    assert!(r.connected && r.cloud && r.available);
    assert_eq!(r.key_saved, Some(false));
    assert_eq!(r.name.as_deref(), Some("Studio server"));
    assert_eq!(
        r.request_url.as_deref(),
        Some("https://llm.example.org/v1/chat/completions")
    );
    let s = t.ai.key_set(AiProviderId::Custom, KEY).unwrap();
    assert_eq!(s.key_saved, Some(true));
    let id = saved_id(&t);
    assert_eq!(
        t.secrets.get(&format!("custom:{id}")).unwrap().as_deref(),
        Some(KEY)
    );
    assert!(
        !super::all_text(t.dir.path()).contains(KEY),
        "never in a file"
    );
    assert!(
        !serde_json::to_string(&t.ai.overview().unwrap())
            .unwrap()
            .contains(KEY)
    );
    assert!(
        t.ai.key_set(AiProviderId::Custom, &"k".repeat(1_280))
            .is_ok()
    );
    assert!(
        t.ai.key_set(AiProviderId::Custom, &"k".repeat(1_281))
            .is_err()
    );
    assert!(
        t.ai.key_set(AiProviderId::Openai, &"k".repeat(513))
            .is_err()
    );
    t.ai.key_clear(AiProviderId::Custom).unwrap();
    assert_eq!(t.secrets.get(&format!("custom:{id}")).unwrap(), None);
}

#[test]
fn what_an_edit_changes() {
    let fake = Fake::start(|_| Reply::text(200, ""));
    let t = with_fake(&fake);
    set(
        &t,
        "Gateway",
        "https://llm.example.org/v1",
        AiEndpointFormat::OpenaiChat,
    );
    t.ai.key_set(AiProviderId::Custom, KEY).unwrap();
    let id = saved_id(&t);
    grant(&t);
    set(
        &t,
        "Gateway two",
        "https://llm.example.org/v1",
        AiEndpointFormat::OpenaiChat,
    );
    assert_eq!(saved_id(&t), id);
    assert!(!t.ai.consent(PROJECT, AiProviderId::Custom).unwrap().needed);
    set(
        &t,
        "Gateway two",
        "https://LLM.example.org:443/openai/v1",
        AiEndpointFormat::OpenaiChat,
    );
    assert_eq!(saved_id(&t), id);
    assert!(t.ai.consent(PROJECT, AiProviderId::Custom).unwrap().needed);
    assert_eq!(
        t.secrets.get(&format!("custom:{id}")).unwrap().as_deref(),
        Some(KEY)
    );
    grant(&t);
    set(
        &t,
        "Gateway two",
        "https://llm.example.org/openai/v1",
        AiEndpointFormat::AnthropicMessages,
    );
    assert!(t.ai.consent(PROJECT, AiProviderId::Custom).unwrap().needed);
    grant(&t);
    let o = set(
        &t,
        "Gateway two",
        "https://other.example.net/v1",
        AiEndpointFormat::AnthropicMessages,
    );
    assert_ne!(saved_id(&t), id);
    assert_eq!(t.secrets.get(&format!("custom:{id}")).unwrap(), None);
    assert_eq!(row(&o).key_saved, Some(false));
    assert!(t.ai.consent(PROJECT, AiProviderId::Custom).unwrap().needed);
}

#[test]
fn remove_and_the_invalid_patches() {
    let fake = Fake::start(|_| Reply::text(200, ""));
    let t = with_fake(&fake);
    set(
        &t,
        "Gateway",
        "https://llm.example.org/v1",
        AiEndpointFormat::OpenaiChat,
    );
    t.ai.key_set(AiProviderId::Custom, KEY).unwrap();
    let id = saved_id(&t);
    grant(&t);
    t.ai.settings_set(&AiSettingsPatch {
        model: Some(AiModelRef {
            provider: AiProviderId::Custom,
            model: "m".into(),
        }),
        add_custom: Some(AiCustomModel {
            provider: AiProviderId::Custom,
            id: "m".into(),
            context: Some(65_536),
        }),
        ..Default::default()
    })
    .unwrap();
    let invalid =
        |p: AiSettingsPatch| matches!(t.ai.settings_set(&p), Err(crate::core::Error::Invalid(_)));
    let input = |name: &str, url: &str| AiEndpointInput {
        name: name.into(),
        base_url: url.into(),
        format: AiEndpointFormat::OpenaiChat,
    };
    assert!(invalid(AiSettingsPatch {
        set_endpoint: Some(input("A", "https://a.example")),
        remove_endpoint: Some(true),
        ..Default::default()
    }));
    assert!(invalid(AiSettingsPatch {
        set_endpoint: Some(input("", "https://a.example")),
        ..Default::default()
    }));
    assert!(invalid(AiSettingsPatch {
        set_endpoint: Some(input("A", "https://a.example/?k=1")),
        ..Default::default()
    }));
    for context in [1_023, 10_000_001] {
        assert!(invalid(AiSettingsPatch {
            add_custom: Some(AiCustomModel {
                provider: AiProviderId::Custom,
                id: "n".into(),
                context: Some(context)
            }),
            ..Default::default()
        }));
    }
    let o =
        t.ai.settings_set(&AiSettingsPatch {
            remove_endpoint: Some(true),
            ..Default::default()
        })
        .unwrap();
    assert!(!row(&o).connected);
    assert_eq!(o.model, None);
    assert!(o.custom.iter().all(|c| c.provider != AiProviderId::Custom));
    assert_eq!(t.secrets.get(&format!("custom:{id}")).unwrap(), None);
    let f = t.ai.settings().unwrap();
    assert!(
        f.consents
            .values()
            .all(|l| !l.contains(&AiProviderId::Custom))
    );
    assert!(
        f.consent_sends
            .values()
            .all(|m| !m.contains_key(&AiProviderId::Custom))
    );
}

#[test]
fn ai_json_keeps_what_it_doesnt_know() {
    let fake = Fake::start(|_| Reply::text(200, ""));
    let t = with_fake(&fake);
    std::fs::create_dir_all(&t.ai.dir).unwrap();
    std::fs::write(
        t.ai.dir.join("ai.json"),
        r#"{"v":1,"keep_fresh":true,"endpoints":[
            {"id":"0a1b2c3d","name":"Later","base_url":"https://x.example","format":"gemini_native","tls":"pinned"},
            {"id":"bad"},
            {"id":"9f8e7d6c","name":"Second","base_url":"http://127.0.0.1:1","format":"openai_chat"}
        ]}"#,
    )
    .unwrap();
    let o = t.ai.overview().unwrap();
    assert!(o.keep_fresh);
    let r = row(&o);
    assert!(
        r.connected && !r.available,
        "a format this build can't speak: not available yet"
    );
    assert_eq!(r.format, None);
    let m = AiModelRef {
        provider: AiProviderId::Custom,
        model: "m".into(),
    };
    let e = t.ai.engine(&m).unwrap();
    assert_eq!(
        e.complete(&req(), &AtomicBool::new(false))
            .unwrap_err()
            .failure,
        AiFailure::NotAvailableYet
    );
    assert_eq!(fake.count(), 0);
    t.ai.settings_set(&AiSettingsPatch {
        keep_fresh: Some(false),
        ..Default::default()
    })
    .unwrap();
    let raw = std::fs::read_to_string(t.ai.dir.join("ai.json")).unwrap();
    assert!(
        raw.contains("\"tls\": \"pinned\"") && raw.contains("Second") && !raw.contains("\"bad\"")
    );
    std::fs::write(
        t.ai.dir.join("ai.json"),
        r#"{"v":1,"keep_fresh":true,"endpoints":"x"}"#,
    )
    .unwrap();
    assert!(t.ai.overview().unwrap().keep_fresh);
}

#[test]
fn local_and_cloud() {
    let fake = Fake::start(|_| Reply::text(200, ""));
    let t = with_fake(&fake);
    set(
        &t,
        "Local",
        &format!("{}/v1", fake.url),
        AiEndpointFormat::OpenaiChat,
    );
    let c = t.ai.consent(PROJECT, AiProviderId::Custom).unwrap();
    assert!(!c.needed);
    assert!(!row(&t.ai.overview().unwrap()).cloud);
    set(
        &t,
        "Cloud",
        "https://llm.example.org/v1",
        AiEndpointFormat::OpenaiChat,
    );
    assert!(t.ai.consent(PROJECT, AiProviderId::Custom).unwrap().needed);
    let f = t.ai.settings().unwrap();
    assert_eq!(
        crate::core::ai::Ai::missing(
            PROJECT,
            AiProviderId::Custom,
            &f,
            false,
            &[AiSend::SceneText]
        ),
        vec![AiSend::SceneText]
    );
}

#[test]
fn an_edit_mid_build_stops_sending() {
    let text = stream("custom_openai", false);
    let fake = Fake::start(move |_| Reply::stream(&text));
    let t = with_fake(&fake);
    set(
        &t,
        "Local",
        &format!("{}/v1", fake.url),
        AiEndpointFormat::OpenaiChat,
    );
    t.ai.key_set(AiProviderId::Custom, "key-A").unwrap();
    let m = AiModelRef {
        provider: AiProviderId::Custom,
        model: "local-model".into(),
    };
    let e = t.ai.engine(&m).unwrap();
    assert_eq!(
        e.complete(&req(), &AtomicBool::new(false)).unwrap().text,
        TEXT
    );
    set(
        &t,
        "Local",
        "http://127.0.0.1:9/v1",
        AiEndpointFormat::OpenaiChat,
    );
    t.ai.key_set(AiProviderId::Custom, "key-B").unwrap();
    let f = e.complete(&req(), &AtomicBool::new(false)).unwrap_err();
    assert_eq!(f.failure, AiFailure::NoCredentials);
    assert_eq!(fake.count(), 1);
    assert!(
        fake.requests()
            .iter()
            .all(|r| !r.all_text().contains("key-B"))
    );
    set(
        &t,
        "Local",
        &format!("{}/v1", fake.url),
        AiEndpointFormat::OpenaiChat,
    );
    let e = t.ai.engine(&m).unwrap();
    t.ai.settings_set(&AiSettingsPatch {
        remove_endpoint: Some(true),
        ..Default::default()
    })
    .unwrap();
    assert_eq!(
        e.complete(&req(), &AtomicBool::new(false))
            .unwrap_err()
            .failure,
        AiFailure::NoCredentials
    );
    assert_eq!(fake.count(), 1);
}

fn list_from(payload: Value, status: u16) -> (AiModelList, Fake, TestAi) {
    let fake = Fake::start(move |_| Reply::json(status, payload.clone()));
    let t = with_fake(&fake);
    set(
        &t,
        "Local",
        &format!("{}/v1", fake.url),
        AiEndpointFormat::OpenaiChat,
    );
    let l = t.ai.models(AiProviderId::Custom, true).unwrap();
    (l, fake, t)
}

#[test]
fn list_rows() {
    let (l, fake, t) = list_from(
        json!({"object": "list", "data": [
            {"id": "qwen3-32b", "object": "model", "max_model_len": 40_960},
            {"id": "text-embedding-nomic", "object": "model"},
            {"id": "llama-3.3-70b", "name": "Llama 3.3 70B", "context_length": 131_072},
            {"id": "  ", "object": "model"},
            {"id": "gemma-3", "object": "model"},
        ]}),
        200,
    );
    assert_eq!(l.failure, None);
    let ids: Vec<_> = l
        .models
        .iter()
        .map(|m| (m.id.as_str(), m.label.as_str(), m.context))
        .collect();
    assert_eq!(
        ids,
        vec![
            ("qwen3-32b", "qwen3-32b", Some(40_960)),
            ("llama-3.3-70b", "Llama 3.3 70B", Some(131_072)),
            ("gemma-3", "gemma-3", None),
        ]
    );
    assert_eq!(fake.requests()[0].target, "/v1/models");
    let m = |id: &str| AiModelRef {
        provider: AiProviderId::Custom,
        model: id.into(),
    };
    let f = t.ai.settings().unwrap();
    assert_eq!(t.ai.context(&m("gemma-3"), &f), models::LOCAL_CONTEXT);
    assert_eq!(t.ai.context(&m("qwen3-32b"), &f), 40_960);
    t.ai.settings_set(&AiSettingsPatch {
        add_custom: Some(AiCustomModel {
            provider: AiProviderId::Custom,
            id: "typed".into(),
            context: Some(65_536),
        }),
        ..Default::default()
    })
    .unwrap();
    assert_eq!(t.ai.context(&m("typed"), &t.ai.settings().unwrap()), 65_536);
    set(
        &t,
        "Cloud",
        "https://llm.example.org/v1",
        AiEndpointFormat::OpenaiChat,
    );
    assert_eq!(
        t.ai.context(&m("x"), &t.ai.settings().unwrap()),
        models::DEFAULT_CONTEXT
    );
}

#[test]
fn no_list_is_no_failure() {
    for status in [404, 405, 501] {
        let (l, _fake, _t) = list_from(json!({"detail": "Not Found"}), status);
        assert_eq!((l.models.len(), l.failure), (0, None), "{status}");
    }
    let (l, _fake, _t) = list_from(json!({"error": "boom"}), 500);
    assert_eq!(l.failure, Some(AiFailure::Unavailable));
    assert!(
        l.models.is_empty(),
        "no catalogue rows for the writer's own endpoint"
    );
}

#[test]
fn the_list_follows_the_endpoint() {
    let (_, fake, t) = list_from(json!({"data": [{"id": "a"}]}), 200);
    t.ai.models(AiProviderId::Custom, false).unwrap();
    assert_eq!(fake.count(), 1, "cached");
    set(
        &t,
        "Local",
        &format!("{}/other/v1", fake.url),
        AiEndpointFormat::OpenaiChat,
    );
    t.ai.models(AiProviderId::Custom, false).unwrap();
    assert_eq!(fake.count(), 2, "fetched again for the new address");
    assert_eq!(fake.requests()[1].target, "/other/v1/models");
}

#[test]
fn a_generic_not_found_code_is_the_address() {
    let f = |status: u16, body: &str| {
        failures::from_http(AiProviderId::Custom, status, body.as_bytes()).failure
    };
    let wrong_path = r#"{"type":"error","error":{"type":"not_found_error","message":"Not Found"}}"#;
    assert_eq!(f(404, wrong_path), AiFailure::EndpointNotFound);
    assert_eq!(
        f(
            404,
            r#"{"error":{"code":404,"status":"NOT_FOUND","message":"Not found"}}"#
        ),
        AiFailure::EndpointNotFound
    );
    let model = r#"{"type":"error","error":{"type":"not_found_error","message":"model: claude-x not found"}}"#;
    assert_eq!(f(404, model), AiFailure::ModelNotFound);
    assert_eq!(
        failures::from_http(AiProviderId::Anthropic, 404, wrong_path.as_bytes()).failure,
        AiFailure::ModelNotFound
    );
}

#[test]
fn a_top_level_message_counts() {
    let body = br#"{"object":"error","message":"This model's maximum context length is 4096 tokens. However, you requested 9000 tokens.","type":"BadRequestError","code":400}"#;
    for p in [AiProviderId::Custom, AiProviderId::Openai] {
        assert_eq!(
            failures::from_http(p, 400, body).failure,
            AiFailure::ContextTooLong,
            "{p:?}"
        );
    }
}

#[test]
fn a_cut_answer_fails() {
    for reason in ["content_filter", "error", "abort"] {
        let s = format!(
            "data: {}\n\ndata: {}\n\ndata: [DONE]\n\n",
            json!({"choices": [{"delta": {"content": "Mara wa"}, "finish_reason": null}]}),
            json!({"choices": [{"delta": {}, "finish_reason": reason}]})
        );
        let fake = Fake::start(move |_| Reply::stream(&s));
        let f = run(&fake, "/v1", AiEndpointFormat::OpenaiChat, "").unwrap_err();
        assert_eq!(f.failure, AiFailure::BadResponse, "{reason}");
        let r = reason.to_string();
        let fake = Fake::start(move |_| {
            Reply::json(
                200,
                json!({"choices": [{"message": {"content": "Mara wa"}, "finish_reason": r}]}),
            )
        });
        let f = run(&fake, "/v1", AiEndpointFormat::OpenaiChat, "").unwrap_err();
        assert_eq!(f.failure, AiFailure::BadResponse, "json {reason}");
    }
}

#[test]
fn the_consented_endpoint_is_the_one_used() {
    let text = stream("custom_openai", false);
    let fake = Fake::start(move |_| Reply::stream(&text));
    let t = with_fake(&fake);
    set(
        &t,
        "Local",
        &format!("{}/v1", fake.url),
        AiEndpointFormat::OpenaiChat,
    );
    let checked = t.ai.settings().unwrap();
    assert!(
        crate::core::ai::Ai::missing(
            PROJECT,
            AiProviderId::Custom,
            &checked,
            false,
            &[AiSend::SceneText]
        )
        .is_empty()
    );
    set(
        &t,
        "Local",
        "https://llm.example.org/v1",
        AiEndpointFormat::OpenaiChat,
    );
    let m = AiModelRef {
        provider: AiProviderId::Custom,
        model: "local-model".into(),
    };
    let e = t.ai.engine_with(&m, &checked);
    let f = e.complete(&req(), &AtomicBool::new(false)).unwrap_err();
    assert_eq!(f.failure, AiFailure::NoCredentials);
    assert_eq!(fake.count(), 0);
}

#[test]
fn a_refused_delete_changes_nothing() {
    use crate::core::ai::secrets::MemorySecrets;
    use std::sync::Arc;
    struct NoDelete(MemorySecrets);
    impl SecretStore for NoDelete {
        fn service(&self) -> &str {
            self.0.service()
        }
        fn get(&self, user: &str) -> crate::core::Result<Option<String>> {
            self.0.get(user)
        }
        fn set(&self, user: &str, secret: &str) -> crate::core::Result<()> {
            self.0.set(user, secret)
        }
        fn delete(&self, _: &str) -> crate::core::Result<()> {
            Err(crate::core::Error::Io {
                path: "keychain".into(),
                source: std::io::Error::other("locked"),
            })
        }
    }
    let fake = Fake::start(|_| Reply::text(200, ""));
    let dir = tempfile::tempdir().unwrap();
    let ai = crate::core::ai::Ai::new(
        dir.path().join("app"),
        Arc::new(crate::core::fs::StdFs),
        Arc::new(NoDelete(MemorySecrets::new("kalem-ai-dev"))),
        fake.net(),
        super::FakeBrowser::idle(),
    );
    let input = |url: &str| AiSettingsPatch {
        set_endpoint: Some(AiEndpointInput {
            name: "G".into(),
            base_url: url.into(),
            format: AiEndpointFormat::OpenaiChat,
        }),
        ..Default::default()
    };
    ai.settings_set(&input("https://a.example/v1")).unwrap();
    ai.key_set(AiProviderId::Custom, KEY).unwrap();
    let before = ai.settings().unwrap();
    assert!(ai.settings_set(&input("https://b.example/v1")).is_err());
    assert!(
        ai.settings_set(&AiSettingsPatch {
            remove_endpoint: Some(true),
            ..Default::default()
        })
        .is_err()
    );
    assert_eq!(ai.settings().unwrap(), before);
    assert_eq!(
        ai.status(AiProviderId::Custom).unwrap().key_saved,
        Some(true)
    );
}
