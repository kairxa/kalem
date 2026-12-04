use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::fake::{Fake, Reply, test_timeouts};
use super::{contract, stream};
use crate::core::ai::engine::{Engine, HttpEngine, Reply as EngineReply, Request};
use crate::core::ai::failures::Fail;
use crate::core::ai::http::{Endpoints, Net, Timeouts};
use crate::core::ai::model::{AiFailure, AiProviderId, AiTokens};
use crate::core::ai::reasoning::{Facts, Think};

const KEY: &str = "sk-test-0123456789";

fn req() -> Request {
    Request {
        model: "test-model".into(),
        instructions: "INSTR".into(),
        shared: Some("e1\tcharacter\tMara\tM\n".into()),
        input: "Scene id: s1\nTitle: T\n\nBody".into(),
        max_output: 600,
        think: Think::Least,
    }
}

fn engine<'a>(net: &'a Net, provider: AiProviderId, endpoint: &str) -> HttpEngine<'a> {
    HttpEngine {
        net,
        provider,
        cred: Box::new(|| Ok(KEY.to_string())),
        endpoint: endpoint.to_string(),
        num_ctx: 131_072,
        facts: Facts::default(),
        context: 131_072,
        memo: None,
        route: None,
        custom: None,
    }
}

fn api(p: AiProviderId) -> &'static str {
    match p {
        AiProviderId::Anthropic => "anthropic",
        AiProviderId::Openai => "openai",
        AiProviderId::Chatgpt => "chatgpt",
        AiProviderId::Gemini => "gemini",
        AiProviderId::Openrouter => "openrouter",
        AiProviderId::Ollama => "ollama",
        AiProviderId::Custom => "custom_openai",
    }
}

fn run(p: AiProviderId, crlf: bool) -> (Result<EngineReply, Fail>, Vec<super::fake::Req>) {
    let text = stream(api(p), crlf);
    let fake = Fake::start(move |_| Reply::stream(&text));
    let net = fake.net();
    let e = engine(&net, p, &fake.url);
    let out = e.complete(&req(), &AtomicBool::new(false));
    (out, fake.requests())
}

const TEXT: &str = "Hello, Mara — the ferry waits. 灯籠";

fn expected_tokens(p: AiProviderId) -> AiTokens {
    let (input, output, cached) = match p {
        AiProviderId::Anthropic => (2060, 9, 2048),
        AiProviderId::Openai | AiProviderId::Chatgpt => (2100, 9, 1920),
        AiProviderId::Gemini => (2050, 9, 0),
        AiProviderId::Openrouter => (2070, 9, 1024),
        AiProviderId::Ollama => (2040, 9, 0),
        AiProviderId::Custom => (2030, 9, 0),
    };
    AiTokens {
        input,
        output,
        cached,
    }
}

const ALL: [AiProviderId; 6] = [
    AiProviderId::Anthropic,
    AiProviderId::Openai,
    AiProviderId::Chatgpt,
    AiProviderId::Gemini,
    AiProviderId::Openrouter,
    AiProviderId::Ollama,
];

#[test]
fn streams_assemble() {
    for p in ALL {
        for crlf in [false, true] {
            let (out, reqs) = run(p, crlf);
            let reply = out.unwrap_or_else(|f| panic!("{p:?} crlf {crlf}: {f:?}"));
            assert_eq!(reply.text, TEXT, "{p:?} crlf {crlf}");
            assert_eq!(reply.tokens, expected_tokens(p), "{p:?} crlf {crlf}");
            assert_eq!(reqs.len(), 1);
        }
    }
}

fn header<'a>(r: &'a super::fake::Req, name: &str) -> &'a str {
    r.header(name).unwrap_or_else(|| panic!("no {name} header"))
}

fn keys(v: &Value) -> Vec<&str> {
    let mut k: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
    k.sort();
    k
}

#[test]
fn exact_requests() {
    let ua = format!("kalem/{}", env!("CARGO_PKG_VERSION"));
    let turns = json!([
        {"role": "user", "content": "e1\tcharacter\tMara\tM\n"},
        {"role": "user", "content": "Scene id: s1\nTitle: T\n\nBody"}
    ]);
    for p in ALL {
        let (_, reqs) = run(p, false);
        let r = &reqs[0];
        assert_eq!(r.method, "POST", "{p:?}");
        assert_eq!(header(r, "user-agent"), ua);
        assert_eq!(header(r, "content-type"), "application/json");
        let body = r.json();
        match p {
            AiProviderId::Custom => unreachable!("the writer's own endpoint: tests/custom.rs"),
            AiProviderId::Anthropic => {
                assert_eq!(r.target, "/v1/messages");
                assert_eq!(header(r, "x-api-key"), KEY);
                assert_eq!(header(r, "anthropic-version"), "2023-06-01");
                assert!(r.header("authorization").is_none());
                assert_eq!(
                    body,
                    json!({
                        "model": "test-model",
                        "max_tokens": 16_600,
                        "output_config": {"effort": "low"},
                        "system": [
                            {"type": "text", "text": "INSTR"},
                            {"type": "text", "text": "e1\tcharacter\tMara\tM\n",
                             "cache_control": {"type": "ephemeral"}}
                        ],
                        "messages": [{"role": "user", "content": "Scene id: s1\nTitle: T\n\nBody"}],
                        "stream": true
                    })
                );
            }
            AiProviderId::Openai => {
                assert_eq!(r.target, "/v1/responses");
                assert_eq!(header(r, "authorization"), format!("Bearer {KEY}"));
                assert_eq!(body["store"], json!(false));
                assert_eq!(body["stream"], json!(true));
                assert_eq!(body["instructions"], json!("INSTR"));
                assert_eq!(body["input"], turns);
                assert_eq!(body["max_output_tokens"], json!(16_600));
                assert_eq!(body["reasoning"], json!({"effort": "low"}));
            }
            AiProviderId::Chatgpt => {
                assert_eq!(r.target, "/v1/responses");
                assert_eq!(header(r, "authorization"), format!("Bearer {KEY}"));
                assert_eq!(
                    keys(&body),
                    [
                        "input",
                        "instructions",
                        "model",
                        "reasoning",
                        "store",
                        "stream"
                    ]
                );
                assert_eq!(body["reasoning"], json!({"effort": "low"}));
                assert_eq!(body["store"], json!(false));
                assert_eq!(body["stream"], json!(true));
                assert_eq!(body["input"], turns);
                assert!(!r.all_text().contains("\"system\""));
            }
            AiProviderId::Gemini => {
                assert_eq!(
                    r.target,
                    "/v1beta/models/test-model:streamGenerateContent?alt=sse"
                );
                assert_eq!(header(r, "x-goog-api-key"), KEY);
                assert!(r.header("authorization").is_none());
                assert_eq!(
                    body["systemInstruction"],
                    json!({"parts": [{"text": "INSTR"}]})
                );
                assert_eq!(
                    body["contents"],
                    json!([{"role": "user", "parts": [
                        {"text": "e1\tcharacter\tMara\tM\n"},
                        {"text": "Scene id: s1\nTitle: T\n\nBody"}
                    ]}])
                );
                assert_eq!(body["generationConfig"], json!({"maxOutputTokens": 16_600}));
            }
            AiProviderId::Openrouter => {
                assert_eq!(r.target, "/api/v1/chat/completions");
                assert_eq!(header(r, "authorization"), format!("Bearer {KEY}"));
                assert_eq!(header(r, "x-title"), "Kalem");
                assert_eq!(body["stream"], json!(true));
                assert_eq!(
                    body["messages"][0],
                    json!({"role": "system", "content": "INSTR"})
                );
                assert_eq!(body["messages"][1], turns[0]);
                assert_eq!(body["messages"][2], turns[1]);
                assert_eq!(body["max_tokens"], json!(16_600));
                assert_eq!(body["reasoning"], json!({"effort": "low", "exclude": true}));
                assert!(body.get("provider").is_none());
            }
            AiProviderId::Ollama => {
                assert_eq!(r.target, "/api/chat");
                assert!(r.header("authorization").is_none());
                assert_eq!(body["stream"], json!(true));
                assert_eq!(body["options"]["num_ctx"], json!(32_768));
                assert_eq!(body["options"]["num_predict"], json!(16_600));
                assert!(body.get("think").is_none());
                assert_eq!(
                    body["messages"][0],
                    json!({"role": "system", "content": "INSTR"})
                );
            }
        }
        let without_auth: String = r
            .headers
            .iter()
            .filter(|(k, _)| {
                !matches!(k.as_str(), "authorization" | "x-api-key" | "x-goog-api-key")
            })
            .map(|(k, v)| format!("{k}:{v}"))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(!without_auth.contains(KEY), "{p:?}");
        assert!(!String::from_utf8_lossy(&r.body).contains(KEY), "{p:?}");
        assert!(!r.target.contains(KEY), "{p:?}");
    }
}

#[test]
fn no_shared_block() {
    let text = stream("anthropic", false);
    let fake = Fake::start(move |_| Reply::stream(&text));
    let net = fake.net();
    let mut r = req();
    r.shared = None;
    engine(&net, AiProviderId::Anthropic, "")
        .complete(&r, &AtomicBool::new(false))
        .unwrap();
    let body = fake.requests()[0].json();
    assert_eq!(body["system"], json!([{"type": "text", "text": "INSTR"}]));
}

#[test]
#[ignore = "timing: scripts/check-m1.sh runs it alone (cargo test -- --ignored --test-threads=1)"]
fn cancel_mid_stream() {
    let first =
        "event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"usage\":{}}}\n\n";
    let fake = Fake::start(move |_| Reply::Stall {
        first: first.as_bytes().to_vec(),
    });
    let net = fake.net();
    let cancel = Arc::new(AtomicBool::new(false));
    let c2 = cancel.clone();
    let at = Arc::new(std::sync::Mutex::new(None::<Instant>));
    let at2 = at.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        *at2.lock().unwrap() = Some(Instant::now());
        c2.store(true, Ordering::SeqCst);
    });
    let out = engine(&net, AiProviderId::Anthropic, "").complete(&req(), &cancel);
    let elapsed = at.lock().unwrap().unwrap().elapsed();
    assert_eq!(out.unwrap_err().failure, AiFailure::Cancelled);
    assert!(elapsed <= Duration::from_millis(100), "{elapsed:?}");
}

#[test]
fn stalled_stream_times_out() {
    let fake = Fake::start(|_| Reply::Stall { first: Vec::new() });
    let net = Net::new(
        Endpoints::at(&fake.url),
        Timeouts {
            total: Duration::from_millis(400),
            ..test_timeouts()
        },
        false,
    );
    let start = Instant::now();
    let out = engine(&net, AiProviderId::Openai, "").complete(&req(), &AtomicBool::new(false));
    let fail = out.unwrap_err();
    assert_eq!(fail.failure, AiFailure::Timeout, "{fail:?}");
    assert!(start.elapsed() < Duration::from_secs(3));
}

#[test]
fn silent_server_times_out() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        let held: Vec<_> = listener.incoming().take(1).collect();
        std::thread::sleep(Duration::from_secs(3));
        drop(held);
    });
    let net = Net::new(
        Endpoints::at(&url),
        Timeouts {
            first_byte: Duration::from_millis(300),
            ..test_timeouts()
        },
        false,
    );
    let out = engine(&net, AiProviderId::Gemini, "").complete(&req(), &AtomicBool::new(false));
    assert_eq!(out.unwrap_err().failure, AiFailure::Timeout);
}

#[test]
fn connection_refused_is_network() {
    let port = 1;
    let net = Net::new(
        Endpoints::at(&format!("http://127.0.0.1:{port}")),
        test_timeouts(),
        false,
    );
    for p in [AiProviderId::Anthropic, AiProviderId::Ollama] {
        let e = engine(&net, p, &format!("http://127.0.0.1:{port}"));
        let out = e.complete(&req(), &AtomicBool::new(false));
        assert_eq!(out.unwrap_err().failure, AiFailure::Network, "{p:?}");
    }
}

#[test]
fn truncated_stream_is_bad_response() {
    for p in ALL {
        let full = stream(api(p), false);
        let cut = full[..full.len() * 2 / 3].to_string();
        let fake = Fake::start(move |_| Reply::stream(&cut));
        let net = fake.net();
        let out = engine(&net, p, &fake.url).complete(&req(), &AtomicBool::new(false));
        let f = out.unwrap_err().failure;
        assert!(matches!(f, AiFailure::BadResponse), "{p:?}: {f:?}");
    }
}

fn provider_of(s: &str) -> AiProviderId {
    serde_json::from_value(json!(s)).unwrap()
}

#[test]
fn error_table() {
    let table = contract();
    let rows = table["errors"].as_array().unwrap();
    assert!(rows.len() >= 30, "{} rows", rows.len());
    let chatgpt_codes = [
        "subscription_sharing_user_not_eligible",
        "subscription_sharing_usage_limit_exceeded",
        "subscription_sharing_usage_unavailable",
        "subscription_sharing_unsupported_capability",
        "subscription_sharing_route_not_supported",
        "subscription_sharing_invalid_user",
        "chatpass_v2_scope_not_authorized",
        "chatpass_v2_invalid_authorization_context",
        "subscription_sharing_user_unavailable",
    ];
    let all = serde_json::to_string(rows).unwrap();
    for c in chatgpt_codes {
        assert!(all.contains(c), "no row for {c}");
    }
    for row in rows {
        let p = provider_of(row["provider"].as_str().unwrap());
        let want: AiFailure = serde_json::from_value(row["failure"].clone()).unwrap();
        let row2 = row.clone();
        let fake = Fake::start(move |_| match row2.get("stream") {
            Some(s) => Reply::stream(s.as_str().unwrap()),
            None => {
                let status = row2["status"].as_u64().unwrap() as u16;
                let mut r = match &row2["body"] {
                    Value::String(s) => Reply::text(status, s),
                    v => Reply::json(status, v.clone()),
                };
                for (k, v) in row2["headers"].as_object().into_iter().flatten() {
                    r = r.with_header(k, v.as_str().unwrap());
                }
                r
            }
        });
        let net = fake.net();
        let out = engine(&net, p, &fake.url).complete(&req(), &AtomicBool::new(false));
        let got = out.map(|_| ()).unwrap_err();
        assert_eq!(got.failure, want, "{}", row["name"]);
        let tries = if want == AiFailure::ContextTooLong {
            2
        } else {
            1
        };
        assert_eq!(fake.count(), tries, "{}: no retry", row["name"]);
        if let Some(d) = &got.detail {
            assert!(d.len() < 80 && !d.contains("message"), "{d}");
        }
    }
}

#[test]
fn retry_after_rule() {
    let ok = stream("openai", false);
    let n = Arc::new(AtomicUsize::new(0));
    let n2 = n.clone();
    let fake = Fake::start(move |_| {
        if n2.fetch_add(1, Ordering::SeqCst) == 0 {
            Reply::json(429, json!({"error": {"code": "rate_limit_exceeded"}}))
                .with_header("retry-after", "1")
        } else {
            Reply::stream(&ok)
        }
    });
    let net = fake.net();
    let start = Instant::now();
    let out = engine(&net, AiProviderId::Openai, "").complete(&req(), &AtomicBool::new(false));
    assert_eq!(out.unwrap().text, TEXT);
    assert_eq!(fake.count(), 2);
    assert!(start.elapsed() >= Duration::from_millis(950));

    let fake = Fake::start(|_| {
        Reply::json(429, json!({"error": {"code": "rate_limit_exceeded"}}))
            .with_header("retry-after", "60")
    });
    let net = fake.net();
    let out = engine(&net, AiProviderId::Openai, "").complete(&req(), &AtomicBool::new(false));
    assert_eq!(out.unwrap_err().failure, AiFailure::RateLimited);
    assert_eq!(fake.count(), 1);

    let fake = Fake::start(|_| {
        Reply::json(
            529,
            json!({"type": "error", "error": {"type": "overloaded_error"}}),
        )
        .with_header("retry-after", "1")
    });
    let net = fake.net();
    let out = engine(&net, AiProviderId::Anthropic, "").complete(&req(), &AtomicBool::new(false));
    assert_eq!(out.unwrap_err().failure, AiFailure::Unavailable);
    assert_eq!(fake.count(), 2);
}

#[test]
fn no_credentials_sends_nothing() {
    let fake = Fake::start(|_| Reply::text(200, ""));
    let net = fake.net();
    let e = HttpEngine {
        net: &net,
        provider: AiProviderId::Anthropic,
        cred: Box::new(|| Err(Fail::new(AiFailure::NoCredentials))),
        endpoint: String::new(),
        num_ctx: 0,
        facts: Facts::default(),
        context: 0,
        memo: None,
        route: None,
        custom: None,
    };
    let out = e.complete(&req(), &AtomicBool::new(false));
    assert_eq!(out.unwrap_err().failure, AiFailure::NoCredentials);
    assert_eq!(fake.count(), 0);
}
