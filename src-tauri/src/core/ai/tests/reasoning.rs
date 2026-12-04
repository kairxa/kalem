use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::fake::{Fake, Reply, test_timeouts};
use super::with_fake;
use crate::core::ai::Ai;
use crate::core::ai::engine::{Engine, HttpEngine, Memo, Request};
use crate::core::ai::http::{Endpoints, Net, Timeouts};
use crate::core::ai::model::*;
use crate::core::ai::models;
use crate::core::ai::reasoning::{
    self, Caps, Control, Facts, HEADROOM, Step, Think, cap, ladder, strip_think,
};
use crate::core::ai::settings::AiFile;

const SENTINEL: &str = "KALEM-THINK-SENTINEL";

fn efforts(v: &[&str], mandatory: bool) -> Caps {
    Caps::Efforts {
        values: Some(v.iter().map(|s| s.to_string()).collect()),
        mandatory,
    }
}

fn first(provider: AiProviderId, model: &str, caps: &Caps, want: Think) -> Option<Control> {
    ladder(provider, model, caps, want)[0].control.clone()
}

#[test]
fn openrouter_efforts_from_the_list() {
    let p = AiProviderId::Openrouter;
    let deepseek = efforts(&["max", "high", "low", "none"], false);
    assert_eq!(
        first(
            p,
            "deepseek/deepseek-v4.1-flash-1017",
            &deepseek,
            Think::Least
        ),
        Some(Control::Effort("none".into()))
    );
    assert_eq!(
        first(p, "m", &deepseek, Think::Low),
        Some(Control::Effort("low".into()))
    );
    assert_eq!(
        first(
            p,
            "m",
            &efforts(&["high", "low", "none"], true),
            Think::Least
        ),
        Some(Control::Effort("low".into()))
    );
    assert_eq!(
        first(p, "m", &efforts(&["turbo", "high"], false), Think::Least),
        Some(Control::Effort("high".into()))
    );
    let any = |mandatory| Caps::Efforts {
        values: None,
        mandatory,
    };
    assert_eq!(
        first(p, "m", &any(false), Think::Least),
        Some(Control::Effort("none".into()))
    );
    assert_eq!(
        first(p, "m", &any(true), Think::Least),
        Some(Control::Effort("low".into()))
    );
    assert_eq!(first(p, "m", &Caps::None, Think::Least), None);
    assert_eq!(
        first(p, "m", &Caps::Unknown, Think::Least),
        Some(Control::Effort("low".into()))
    );
}

#[test]
fn the_writers_level() {
    use AiProviderId::*;
    let deepseek = efforts(&["max", "high", "low", "none"], false);
    let e = |p, c: &Caps, w| first(p, "m", c, w);
    assert_eq!(
        e(Openrouter, &deepseek, Think::Medium),
        Some(Control::Effort("high".into()))
    );
    assert_eq!(
        e(Openrouter, &deepseek, Think::High),
        Some(Control::Effort("high".into()))
    );
    assert_eq!(
        e(Openrouter, &efforts(&["low", "none"], false), Think::High),
        Some(Control::Effort("low".into()))
    );
    assert_eq!(
        e(Openai, &Caps::Unknown, Think::Medium),
        Some(Control::Effort("medium".into()))
    );
    assert_eq!(
        e(Anthropic, &Caps::Unknown, Think::High),
        Some(Control::Effort("high".into()))
    );
    assert_eq!(
        e(
            Anthropic,
            &efforts(&["low", "medium", "high", "max"], false),
            Think::Medium
        ),
        Some(Control::Effort("medium".into()))
    );
    let g = |m: &str, w| first(Gemini, m, &Caps::Unknown, w);
    assert_eq!(
        g("gemini-3.8-flash", Think::Medium),
        Some(Control::GeminiLevel("MEDIUM"))
    );
    assert_eq!(
        g("gemini-3.8-flash", Think::High),
        Some(Control::GeminiLevel("HIGH"))
    );
    assert_eq!(
        g("gemini-2.5-flash", Think::High),
        Some(Control::GeminiBudget(24_576))
    );
    assert_eq!(
        first(Ollama, "gpt-oss:20b", &Caps::Unknown, Think::High),
        Some(Control::OllamaThink(json!("high")))
    );
    assert_eq!(
        first(Ollama, "qwen3", &efforts(&[], false), Think::Medium),
        Some(Control::OllamaThink(Value::Bool(true)))
    );
    let f = Facts {
        caps: deepseek.clone(),
        ..Facts::default()
    };
    assert!(
        reasoning::expected_for(Openrouter, "m", &f, Think::High)
            > reasoning::expected_for(Openrouter, "m", &f, Think::Medium)
    );
}

#[test]
fn the_other_providers() {
    use AiProviderId::*;
    let g = |m: &str, w| first(Gemini, m, &Caps::Unknown, w);
    assert_eq!(
        g("gemini-3.8-flash", Think::Least),
        Some(Control::GeminiLevel("LOW"))
    );
    assert_eq!(
        g("gemini-4-pro", Think::Low),
        Some(Control::GeminiLevel("LOW"))
    );
    assert_eq!(g("gemini-3.8-flash-lite", Think::Least), None);
    assert_eq!(
        g("gemini-2.5-flash", Think::Least),
        Some(Control::GeminiBudget(0))
    );
    assert_eq!(
        g("gemini-2.5-pro", Think::Least),
        Some(Control::GeminiBudget(128))
    );
    assert_eq!(g("gemini-2.5-flash-lite", Think::Least), None);
    assert_eq!(g("gemma-3-27b-it", Think::Least), None);
    assert_eq!(
        first(Gemini, "gemini-3.8-flash", &Caps::None, Think::Least),
        None
    );

    let a = |c: &Caps| first(Anthropic, "claude-opus-5-5", c, Think::Least);
    assert_eq!(a(&Caps::Unknown), Some(Control::Effort("low".into())));
    assert_eq!(
        a(&efforts(&["low", "medium", "high"], false)),
        Some(Control::Effort("low".into()))
    );
    assert_eq!(a(&efforts(&["high"], false)), None);
    assert_eq!(a(&Caps::None), None);

    assert_eq!(first(Ollama, "qwen3", &Caps::Unknown, Think::Least), None);
    assert_eq!(
        first(Ollama, "qwen3", &efforts(&[], false), Think::Least),
        Some(Control::OllamaThink(Value::Bool(false)))
    );
    assert_eq!(
        first(Ollama, "gpt-oss:20b", &Caps::Unknown, Think::Least),
        Some(Control::OllamaThink(json!("low")))
    );
}

#[test]
fn caps_from_the_lists() {
    let m = json!({"id": "x", "reasoning": {"mandatory": false, "supported_efforts": ["max", "high", "low", "none"], "default_effort": "high"}});
    assert_eq!(
        reasoning::openrouter_caps(&m),
        efforts(&["max", "high", "low", "none"], false)
    );
    let old = json!({"id": "x", "supported_parameters": ["max_tokens", "reasoning"]});
    assert_eq!(
        reasoning::openrouter_caps(&old),
        Caps::Efforts {
            values: None,
            mandatory: false
        }
    );
    let plain = json!({"id": "x", "supported_parameters": ["max_tokens"]});
    assert_eq!(reasoning::openrouter_caps(&plain), Caps::None);
    assert_eq!(
        reasoning::openrouter_caps(&json!({"id": "x"})),
        Caps::Unknown
    );

    let opus = json!({"id": "claude-opus-5-5", "max_tokens": 128000, "capabilities": {"effort": {"supported": true, "low": {"supported": true}, "medium": {"supported": true}, "high": {"supported": true}, "max": {"supported": true}}}});
    assert_eq!(
        reasoning::anthropic_caps(&opus),
        efforts(&["low", "medium", "high", "max"], false)
    );
    let older = json!({"id": "claude-haiku-4-5", "capabilities": {"effort": {"supported": false}}});
    assert_eq!(reasoning::anthropic_caps(&older), Caps::None);

    let list = json!({"data": [
        {"id": "deepseek/deepseek-v4.1-flash-1017", "reasoning": {"mandatory": false, "supported_efforts": ["low", "none"]}, "top_provider": {"max_completion_tokens": 393216}},
        {"id": "plain/model", "supported_parameters": ["max_tokens"]}
    ]});
    let f = models::parse_facts(AiProviderId::Openrouter, &list);
    assert_eq!(f.len(), 2);
    assert_eq!(f[0].0, "deepseek/deepseek-v4.1-flash-1017");
    assert_eq!(f[0].1.max_out, Some(393_216));
    assert_eq!(f[1].1.caps, Caps::None);
    let gem = json!({"models": [{"name": "models/gemini-3.8-flash", "thinking": true, "outputTokenLimit": 65536}, {"name": "models/gemini-2.0-flash", "thinking": false}]});
    let f = models::parse_facts(AiProviderId::Gemini, &gem);
    assert_eq!(
        f[0],
        (
            "gemini-3.8-flash".into(),
            Facts {
                caps: Caps::Unknown,
                max_out: Some(65_536),
                price: None,
            }
        )
    );
    assert_eq!(f[1].1.caps, Caps::None);
}

#[test]
fn prices_and_expected_reasoning() {
    let list = json!({"data": [
        {"id": "a/priced", "pricing": {"prompt": "0.0000003", "completion": "0.0000012"}},
        {"id": "a/free", "pricing": {"prompt": "0", "completion": "0"}},
        {"id": "a/varies", "pricing": {"prompt": "-1", "completion": "-1"}},
        {"id": "a/none"}
    ]});
    let f = models::parse_facts(AiProviderId::Openrouter, &list);
    let p = |i: usize| {
        f[i].1
            .price
            .map(|(a, b)| ((a * 1e6).round() / 1e6, (b * 1e6).round() / 1e6))
    };
    assert_eq!(p(0), Some((0.3, 1.2)));
    assert_eq!(p(1), Some((0.0, 0.0)));
    assert_eq!(p(2), None);
    assert_eq!(p(3), None);

    let or = AiProviderId::Openrouter;
    let deepseek = Facts {
        caps: efforts(&["max", "high", "low", "none"], false),
        ..Facts::default()
    };
    assert_eq!(reasoning::expected_for(or, "m", &deepseek, Think::Least), 0);
    assert_eq!(
        reasoning::expected_for(or, "m", &deepseek, Think::Low),
        2_000
    );
    let r1 = Facts {
        caps: efforts(&["high", "low", "none"], true),
        ..Facts::default()
    };
    assert_eq!(reasoning::expected_for(or, "m", &r1, Think::Least), 800);
    assert_eq!(
        reasoning::expected_for(or, "m", &Facts::default(), Think::Low),
        0
    );
    let none = Facts {
        caps: Caps::None,
        ..Facts::default()
    };
    assert_eq!(reasoning::expected_for(or, "m", &none, Think::Low), 0);
    let g = AiProviderId::Gemini;
    assert_eq!(
        reasoning::expected_for(g, "gemini-3.8-flash", &Facts::default(), Think::Least),
        800
    );
    assert_eq!(
        reasoning::expected_for(g, "gemini-2.5-flash", &Facts::default(), Think::Least),
        0
    );
}

#[test]
fn the_cap() {
    let head = Step {
        control: None,
        headroom: true,
    };
    let bare = Step {
        control: None,
        headroom: false,
    };
    assert_eq!(
        cap(600, &head, HEADROOM, None, 1_000_000, 500),
        600 + HEADROOM
    );
    assert_eq!(cap(600, &bare, HEADROOM, None, 1_000_000, 500), 600);
    assert_eq!(
        cap(600, &head, HEADROOM, Some(8_192), 1_000_000, 500),
        8_192
    );
    assert_eq!(
        cap(600, &head, HEADROOM, None, 10_000, 4_000),
        10_000 - 4_000 - 200 - 256
    );
    assert_eq!(cap(4_000, &head, HEADROOM, None, 4_100, 3_000), 4_000);
    assert_eq!(reasoning::headroom(Think::Low), HEADROOM);
    assert!(reasoning::headroom(Think::High) > reasoning::headroom(Think::Medium));
    assert_eq!(
        cap(
            600,
            &head,
            reasoning::headroom(Think::High),
            None,
            1_000_000,
            500
        ),
        32_600
    );
}

#[test]
fn think_blocks_are_stripped_only_at_the_start() {
    assert_eq!(
        strip_think("<think>plan</think>\n{\"a\":1}", true),
        "{\"a\":1}"
    );
    assert_eq!(
        strip_think("  <think>a</think><think>b</think>answer", true),
        "answer"
    );
    assert_eq!(strip_think("plan, more plan</think>answer", true), "answer");
    assert_eq!(
        strip_think(
            "Okay, let's see.\n\nThe scene is short.\n</think>\n\nParis.",
            true
        ),
        "Paris."
    );
    let quoted = "First line.\n\nShe typed </think> and stopped.";
    assert_eq!(strip_think(quoted, true), quoted);
    let own = "Plan.\n\nMore.\n</think>\nAnswer.";
    assert_eq!(strip_think(own, false), own);
    assert_eq!(strip_think("<think>never closed", true), "");
    let prose = "She wrote <think> on the board.";
    assert_eq!(strip_think(prose, true), prose);
    assert_eq!(
        strip_think("Answer.\n\n<think>x</think>", true),
        "Answer.\n\n<think>x</think>"
    );
}

fn req(think: Think) -> Request {
    Request {
        model: "deepseek/deepseek-v4.1-flash-1017".into(),
        instructions: "INSTR".into(),
        shared: None,
        input: "Scene".into(),
        max_output: 600,
        think,
    }
}

fn engine<'a>(
    net: &'a Net,
    p: AiProviderId,
    url: &str,
    facts: Facts,
    memo: Option<&'a Memo>,
) -> HttpEngine<'a> {
    HttpEngine {
        net,
        provider: p,
        cred: Box::new(|| Ok("sk-test".to_string())),
        endpoint: url.to_string(),
        num_ctx: 32_768,
        facts,
        context: 1_000_000,
        memo,
        route: None,
        custom: None,
    }
}

fn sse(events: &[Value]) -> String {
    events.iter().map(|e| format!("data: {e}\n\n")).collect()
}

fn anthropic_sse(events: &[Value]) -> String {
    events
        .iter()
        .map(|e| format!("event: {}\ndata: {e}\n\n", e["type"].as_str().unwrap()))
        .collect()
}

fn thinking_stream(p: AiProviderId) -> String {
    match p {
        AiProviderId::Custom => unreachable!("the writer's own endpoint: tests/custom.rs"),
        AiProviderId::Anthropic => anthropic_sse(&[
            json!({"type": "message_start", "message": {"usage": {"input_tokens": 9, "output_tokens": 1}}}),
            json!({"type": "content_block_start", "index": 0, "content_block": {"type": "thinking", "thinking": ""}}),
            json!({"type": "content_block_delta", "index": 0, "delta": {"type": "thinking_delta", "thinking": SENTINEL}}),
            json!({"type": "content_block_delta", "index": 0, "delta": {"type": "signature_delta", "signature": "sig"}}),
            json!({"type": "content_block_stop", "index": 0}),
            json!({"type": "content_block_start", "index": 1, "content_block": {"type": "text", "text": ""}}),
            json!({"type": "content_block_delta", "index": 1, "delta": {"type": "text_delta", "text": "{\"ok\":1}"}}),
            json!({"type": "message_delta", "delta": {"stop_reason": "end_turn"}, "usage": {"output_tokens": 40}}),
            json!({"type": "message_stop"}),
        ]),
        AiProviderId::Openai | AiProviderId::Chatgpt => sse(&[
            json!({"type": "response.reasoning_summary_text.delta", "delta": SENTINEL}),
            json!({"type": "response.output_text.delta", "delta": "{\"ok\":1}"}),
            json!({"type": "response.completed", "response": {"usage": {"input_tokens": 9, "output_tokens": 40}}}),
        ]),
        AiProviderId::Gemini => sse(&[
            json!({"candidates": [{"content": {"parts": [{"text": SENTINEL, "thought": true}]}}]}),
            json!({"candidates": [{"content": {"parts": [{"text": "{\"ok\":1}"}]}, "finishReason": "STOP"}], "usageMetadata": {"promptTokenCount": 9, "candidatesTokenCount": 5, "thoughtsTokenCount": 35}}),
        ]),
        AiProviderId::Openrouter => {
            ": OPENROUTER PROCESSING\n\n".to_string()
                + &sse(&[
                    json!({"choices": [{"delta": {"content": "", "reasoning": SENTINEL, "reasoning_details": [{"type": "reasoning.text", "text": SENTINEL}]}}]}),
                    json!({"choices": [{"delta": {"content": "", "reasoning_content": SENTINEL}}]}),
                    json!({"choices": [{"delta": {"content": "{\"ok\":1}"}}]}),
                    json!({"choices": [{"delta": {}, "finish_reason": "stop"}], "usage": {"prompt_tokens": 9, "completion_tokens": 40, "completion_tokens_details": {"reasoning_tokens": 35}}}),
                ])
                + "data: [DONE]\n\n"
        }
        AiProviderId::Ollama => [
            json!({"message": {"role": "assistant", "content": "", "thinking": SENTINEL}, "done": false}),
            json!({"message": {"role": "assistant", "content": "{\"ok\":1}"}, "done": false}),
            json!({"message": {"role": "assistant", "content": ""}, "done": true, "done_reason": "stop", "prompt_eval_count": 9, "eval_count": 40}),
        ]
        .iter()
        .map(|v| format!("{v}\n"))
        .collect(),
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
fn reasoning_first_streams_keep_only_the_answer() {
    for p in ALL {
        let text = thinking_stream(p);
        let fake = Fake::start(move |_| Reply::stream(&text));
        let net = fake.net();
        let r = engine(&net, p, &fake.url, Facts::default(), None)
            .complete(&req(Think::Least), &AtomicBool::new(false))
            .unwrap_or_else(|f| panic!("{p:?}: {f:?}"));
        assert_eq!(r.text, "{\"ok\":1}", "{p:?}");
        assert!(r.tokens.output >= 40, "{p:?}: reasoning counts as output");
    }
}

#[test]
fn inline_think_in_the_content_is_stripped() {
    let text = sse(&[
        json!({"choices": [{"delta": {"content": "<think>"}}]}),
        json!({"choices": [{"delta": {"content": SENTINEL}}]}),
        json!({"choices": [{"delta": {"content": "</think>\n{\"ok\":1}"}, "finish_reason": "stop"}]}),
    ]) + "data: [DONE]\n\n";
    let fake = Fake::start(move |_| Reply::stream(&text));
    let net = fake.net();
    let r = engine(&net, AiProviderId::Openrouter, "", Facts::default(), None)
        .complete(&req(Think::Least), &AtomicBool::new(false))
        .unwrap();
    assert_eq!(r.text, "{\"ok\":1}");
}

fn answer() -> String {
    sse(&[json!({"choices": [{"delta": {"content": "{\"ok\":1}"}, "finish_reason": "stop"}]})])
        + "data: [DONE]\n\n"
}

#[test]
fn openrouter_request_for_a_reasoning_model() {
    let fake = Fake::start(|_| Reply::stream(&answer()));
    let net = fake.net();
    let facts = Facts {
        caps: efforts(&["max", "high", "low", "none"], false),
        max_out: Some(393_216),
        price: None,
    };
    let mut e = engine(&net, AiProviderId::Openrouter, "", facts, None);
    e.route = Some(json!({"zdr": true, "order": ["deepseek"], "allow_fallbacks": false}));
    e.complete(&req(Think::Least), &AtomicBool::new(false))
        .unwrap();
    let body = fake.requests()[0].json();
    assert_eq!(
        body["reasoning"],
        json!({"effort": "none", "exclude": true})
    );
    assert_eq!(body["max_tokens"], json!(600 + HEADROOM));
    assert_eq!(
        body["provider"],
        json!({"zdr": true, "order": ["deepseek"], "allow_fallbacks": false, "require_parameters": true})
    );
}

#[test]
fn the_ladder_and_its_memory() {
    let calls = Arc::new(Mutex::new(0usize));
    let c = calls.clone();
    let fake = Fake::start(move |r| {
        *c.lock().unwrap() += 1;
        if r.json().get("reasoning").is_some() {
            Reply::json(
                400,
                json!({"error": {"message": "Unsupported parameter: 'reasoning.effort' is not supported with this model.", "type": "invalid_request_error", "param": "reasoning.effort", "code": "unsupported_parameter"}}),
            )
        } else {
            Reply::stream(&sse(&[
                json!({"type": "response.output_text.delta", "delta": "ok"}),
                json!({"type": "response.completed", "response": {"usage": {}}}),
            ]))
        }
    });
    let net = fake.net();
    let memo: Memo = Mutex::new(Default::default());
    let e = engine(
        &net,
        AiProviderId::Openai,
        "",
        Facts::default(),
        Some(&memo),
    );
    let mut r = req(Think::Least);
    r.model = "gpt-4o".into();
    assert_eq!(e.complete(&r, &AtomicBool::new(false)).unwrap().text, "ok");
    let reqs = fake.requests();
    assert_eq!(reqs.len(), 2);
    assert_eq!(reqs[0].json()["reasoning"], json!({"effort": "low"}));
    assert!(reqs[1].json().get("reasoning").is_none());
    e.complete(&r, &AtomicBool::new(false)).unwrap();
    assert_eq!(fake.requests().len(), 3);
    assert!(fake.requests()[2].json().get("reasoning").is_none());
}

#[test]
fn the_last_step_drops_the_room() {
    let fake = Fake::start(|r| {
        if r.json()["max_tokens"].as_u64() == Some(600) {
            Reply::stream(&answer())
        } else {
            Reply::json(
                400,
                json!({"error": {"message": "max_tokens is too large", "code": 400}}),
            )
        }
    });
    let net = fake.net();
    let e = engine(&net, AiProviderId::Openrouter, "", Facts::default(), None);
    e.complete(&req(Think::Least), &AtomicBool::new(false))
        .unwrap();
    let bodies: Vec<Value> = fake.requests().iter().map(|r| r.json()).collect();
    assert_eq!(bodies.len(), 3);
    assert!(bodies[0].get("reasoning").is_some());
    assert!(bodies[1].get("reasoning").is_none());
    assert_eq!(bodies[1]["max_tokens"], json!(600 + HEADROOM));
    assert_eq!(bodies[2]["max_tokens"], json!(600));
}

#[test]
fn no_ladder_for_other_failures() {
    for (status, body) in [
        (
            401,
            json!({"error": {"type": "authentication_error", "message": "x"}}),
        ),
        (
            404,
            json!({"error": {"type": "not_found_error", "message": "x"}}),
        ),
        (
            400,
            json!({"error": {"type": "invalid_request_error", "message": "prompt is too long: 300000 tokens"}}),
        ),
    ] {
        let b = body.clone();
        let fake = Fake::start(move |_| Reply::json(status, b.clone()));
        let net = fake.net();
        let e = engine(&net, AiProviderId::Anthropic, "", Facts::default(), None);
        assert!(
            e.complete(&req(Think::Least), &AtomicBool::new(false))
                .is_err()
        );
        let want = if status == 400 { 2 } else { 1 };
        assert_eq!(fake.count(), want, "{status} {body}");
    }
}

#[test]
fn idle_silence_times_out() {
    let fake = Fake::start(|_| Reply::Stall {
        first: b": OPENROUTER PROCESSING\n\n".to_vec(),
    });
    let net = Net::new(
        Endpoints::at(&fake.url),
        Timeouts {
            idle: Duration::from_millis(300),
            ..test_timeouts()
        },
        false,
    );
    let start = Instant::now();
    let out = engine(&net, AiProviderId::Openrouter, "", Facts::default(), None)
        .complete(&req(Think::Least), &AtomicBool::new(false));
    assert_eq!(out.unwrap_err().failure, AiFailure::Timeout);
    assert!(start.elapsed() < Duration::from_secs(3));
}

#[test]
fn openrouter_routing() {
    let m = |id: &str| AiModelRef {
        provider: AiProviderId::Openrouter,
        model: id.into(),
    };
    let mut file = AiFile::default();
    assert_eq!(Ai::route(&m("a/b"), &file), Some(json!({"zdr": true})));
    file.openrouter = Some(AiOpenrouterRoute {
        private: false,
        pin: Some(AiOpenrouterPin {
            model: "a/b".into(),
            host: "deepseek".into(),
            label: "DeepSeek".into(),
        }),
    });
    assert_eq!(
        Ai::route(&m("a/b"), &file),
        Some(json!({"order": ["deepseek"], "allow_fallbacks": false}))
    );
    assert_eq!(Ai::route(&m("c/d"), &file), None);
    let other = AiModelRef {
        provider: AiProviderId::Anthropic,
        model: "a/b".into(),
    };
    assert_eq!(Ai::route(&other, &file), None);
}

#[test]
fn openrouter_hosts() {
    let fake = Fake::start(|r| match r.path() {
        "/api/v1/endpoints/zdr" => Reply::json(
            200,
            json!({"data": [
                {"model_id": "deepseek/deepseek-v4.1-flash-1017", "tag": "deepinfra/fp8/priority"},
                {"model_id": "other/model", "tag": "deepseek"}
            ]}),
        ),
        "/api/v1/models/deepseek/deepseek-v4.1-flash-1017/endpoints" => Reply::json(
            200,
            json!({"data": {"id": "x", "endpoints": [
                {"provider_name": "DeepInfra", "tag": "deepinfra/fp8"},
                {"provider_name": "DeepSeek", "tag": "deepseek"},
                {"provider_name": "DeepInfra", "tag": "deepinfra/fp8/priority"},
                {"provider_name": "Broken", "tag": ""}
            ]}}),
        ),
        p => panic!("{p}"),
    });
    let t = with_fake(&fake);
    let out = t.ai.openrouter_hosts("deepseek/deepseek-v4.1-flash-1017");
    assert_eq!((out.failure, out.zdr_known), (None, true));
    let hosts: Vec<(&str, &str, bool)> = out
        .hosts
        .iter()
        .map(|h| (h.host.as_str(), h.label.as_str(), h.zdr))
        .collect();
    assert_eq!(
        hosts,
        [
            ("deepinfra", "DeepInfra", true),
            ("deepseek", "DeepSeek", false)
        ]
    );

    let half = Fake::start(|r| {
        if r.path() == "/api/v1/endpoints/zdr" {
            Reply::json(503, json!({"error": {"message": "x"}}))
        } else {
            Reply::json(
                200,
                json!({"data": {"endpoints": [{"provider_name": "DeepSeek", "tag": "deepseek"}]}}),
            )
        }
    });
    let t = with_fake(&half);
    let out = t.ai.openrouter_hosts("a/b");
    assert_eq!(
        (out.hosts.len(), out.zdr_known, out.failure),
        (1, false, None)
    );

    let down = Fake::start(|_| Reply::json(503, json!({"error": {"message": "x"}})));
    let t = with_fake(&down);
    let out = t.ai.openrouter_hosts("a/b");
    assert_eq!(
        (out.hosts.len(), out.failure),
        (0, Some(AiFailure::Unavailable))
    );
}

#[test]
fn the_connection_test_wants_an_answer() {
    let cases = [
        (
            sse(&[
                json!({"choices": [{"delta": {"content": "", "reasoning": SENTINEL}}]}),
                json!({"choices": [{"delta": {}, "finish_reason": "length"}]}),
            ]) + "data: [DONE]\n\n",
            Some(AiFailure::OutOfRoom),
        ),
        (
            sse(&[json!({"choices": [{"delta": {}, "finish_reason": "stop"}]})])
                + "data: [DONE]\n\n",
            Some(AiFailure::BadResponse),
        ),
        (answer(), None),
    ];
    for (stream, want) in cases {
        let s = stream.clone();
        let fake = Fake::start(move |r| {
            if r.path().ends_with("/models") {
                Reply::json(200, json!({"data": []}))
            } else {
                Reply::stream(&s)
            }
        });
        let t = with_fake(&fake);
        t.ai.key_set(AiProviderId::Openrouter, "sk-or-test")
            .unwrap();
        let out =
            t.ai.test(&AiModelRef {
                provider: AiProviderId::Openrouter,
                model: "a/b".into(),
            })
            .unwrap();
        let got = match out {
            AiTestResult::Ok { .. } => None,
            AiTestResult::Failed { failure, .. } => Some(failure),
        };
        assert_eq!(got, want, "{stream}");
        let chat = fake
            .requests()
            .into_iter()
            .find(|r| r.path() == "/api/v1/chat/completions")
            .unwrap();
        assert_eq!(chat.json()["max_tokens"], json!(16 + HEADROOM));
    }
}

#[test]
fn reasoning_is_never_logged() {
    for p in ALL {
        let text = thinking_stream(p);
        let fake = Fake::start(move |_| Reply::stream(&text));
        let net = fake.net();
        let _ = engine(&net, p, &fake.url, Facts::default(), None)
            .complete(&req(Think::Least), &AtomicBool::new(false));
    }
    assert!(!crate::core::ai::log::captured().contains(SENTINEL));
}

#[test]
fn a_refused_value_is_remembered_as_that_value() {
    let fake = Fake::start(|r| {
        if r.json()["generationConfig"]["thinkingConfig"]["thinkingLevel"] == "MEDIUM" {
            Reply::json(
                400,
                json!({"error": {"status": "INVALID_ARGUMENT", "message": "thinking_level MEDIUM is not supported"}}),
            )
        } else {
            Reply::stream(&sse(&[
                json!({"candidates": [{"content": {"parts": [{"text": "ok"}]}, "finishReason": "STOP"}]}),
            ]))
        }
    });
    let net = fake.net();
    let memo: Memo = Mutex::new(Default::default());
    let e = engine(
        &net,
        AiProviderId::Gemini,
        "",
        Facts::default(),
        Some(&memo),
    );
    let mut r = req(Think::Medium);
    r.model = "gemini-3.8-pro".into();
    e.complete(&r, &AtomicBool::new(false)).unwrap();
    assert_eq!(fake.count(), 2);
    r.think = Think::Low;
    e.complete(&r, &AtomicBool::new(false)).unwrap();
    let last = fake.requests().last().unwrap().json();
    assert_eq!(
        last["generationConfig"]["thinkingConfig"],
        json!({"thinkingLevel": "LOW"})
    );
    r.think = Think::Medium;
    let n = fake.count();
    e.complete(&r, &AtomicBool::new(false)).unwrap();
    assert_eq!(fake.count(), n + 1);
    assert!(
        fake.requests().last().unwrap().json()["generationConfig"]
            .get("thinkingConfig")
            .is_none()
    );
}

#[test]
fn openrouter_requested_parameters_drop_the_field() {
    let fake = Fake::start(|r| {
        if r.json().get("reasoning").is_some() {
            Reply::json(
                404,
                json!({"error": {"code": 404, "message": "No endpoints found that can handle the requested parameters."}}),
            )
        } else {
            Reply::stream(&answer())
        }
    });
    let net = fake.net();
    let facts = Facts {
        caps: efforts(&["low", "none"], false),
        ..Facts::default()
    };
    let mut e = engine(&net, AiProviderId::Openrouter, "", facts, None);
    e.route = Some(json!({"zdr": true}));
    e.complete(&req(Think::Least), &AtomicBool::new(false))
        .unwrap();
    let bodies: Vec<Value> = fake.requests().iter().map(|r| r.json()).collect();
    assert_eq!(bodies.len(), 2);
    assert_eq!(bodies[0]["provider"]["require_parameters"], json!(true));
    assert_eq!(bodies[1]["provider"], json!({"zdr": true}));
}

#[test]
fn openrouter_no_endpoints_means_two_things() {
    use crate::core::ai::failures::from_http;
    let f = |m: &str| {
        from_http(
            AiProviderId::Openrouter,
            404,
            json!({"error": {"code": 404, "message": m}})
                .to_string()
                .as_bytes(),
        )
        .failure
    };
    assert_eq!(
        f("No endpoints found matching your data policy (Zero data retention)."),
        AiFailure::NoRoute
    );
    assert_eq!(
        f("No allowed providers are available for the selected model."),
        AiFailure::NoRoute
    );
    assert_eq!(
        f("No endpoints found for deepseek/old-model:free."),
        AiFailure::ModelNotFound
    );
}

#[test]
fn a_book_that_quotes_the_tag_keeps_its_words() {
    let quoted = "She types </think> and the screen goes dark.";
    assert_eq!(strip_think(quoted, false), quoted);
    let answer = "Mara waits.\n\nLater she types </think> into the terminal.";
    assert_eq!(strip_think(answer, true), answer);
}

#[test]
fn a_bad_routing_value_loses_nothing_else() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("ai.json"),
        r#"{"v":1,"keep_fresh":true,"openrouter":{"private":"strict","pin":7}}"#,
    )
    .unwrap();
    let f = crate::core::ai::settings::load(&crate::core::fs::StdFs, dir.path()).unwrap();
    assert!(f.keep_fresh);
    assert_eq!(f.openrouter, None);
    let r: AiOpenrouterRoute = serde_json::from_value(json!({"pin": null})).unwrap();
    assert!(r.private);
}

#[test]
fn a_model_id_with_dot_segments_lists_no_hosts() {
    let fake = Fake::start(|_| Reply::json(200, json!({"data": {"endpoints": []}})));
    let t = with_fake(&fake);
    for id in ["../../x", "a//b", "./a"] {
        let out = t.ai.openrouter_hosts(id);
        assert_eq!(out.failure, Some(AiFailure::ModelNotFound), "{id}");
    }
    assert_eq!(fake.count(), 0);
}

#[test]
fn ollama_thinkers_from_api_show() {
    assert_eq!(
        models::ollama_caps(&json!({"capabilities": ["completion", "thinking"]})),
        Caps::Efforts {
            values: None,
            mandatory: false
        }
    );
    assert_eq!(
        models::ollama_caps(&json!({"capabilities": ["completion"]})),
        Caps::None
    );
    assert_eq!(models::ollama_caps(&json!({})), Caps::Unknown);
    let thinker = Caps::Efforts {
        values: None,
        mandatory: false,
    };
    assert_eq!(
        first(AiProviderId::Ollama, "qwen3", &thinker, Think::Least),
        Some(Control::OllamaThink(Value::Bool(false)))
    );
    assert_eq!(
        first(AiProviderId::Ollama, "qwen3", &thinker, Think::High),
        Some(Control::OllamaThink(Value::Bool(true)))
    );
}

#[test]
fn a_new_routing_forgets_refusals() {
    let fake = Fake::start(|_| Reply::json(200, json!({})));
    let t = with_fake(&fake);
    t.ai.memo.lock().unwrap().insert(
        (AiProviderId::Openrouter, "|a/b".into()),
        reasoning::Refused {
            controls: vec![],
            headroom: true,
        },
    );
    t.ai.memo.lock().unwrap().insert(
        (AiProviderId::Anthropic, "|m".into()),
        reasoning::Refused {
            controls: vec![],
            headroom: true,
        },
    );
    t.ai.settings_set(&AiSettingsPatch {
        openrouter: Some(AiOpenrouterRoute {
            private: false,
            pin: None,
        }),
        ..Default::default()
    })
    .unwrap();
    let memo = t.ai.memo.lock().unwrap();
    assert!(!memo.contains_key(&(AiProviderId::Openrouter, "|a/b".into())));
    assert!(memo.contains_key(&(AiProviderId::Anthropic, "|m".into())));
}
