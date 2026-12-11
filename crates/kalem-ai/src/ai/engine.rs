use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::endpoint::{self, EndpointSpec};
use super::failures::{self, Fail};
use super::http::{Body, HttpReq, Net, Sse, Stream, each_line, enc};
use super::log::log;
use super::model::{AiEndpointFormat, AiFailure, AiProviderId, AiTokens};
use super::models;
use super::reasoning::{self, Control, Drop, Facts, Refused, Step, Think};
use super::tokens::tokens;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub model: String,
    pub instructions: String,
    pub shared: Option<String>,
    pub input: String,
    pub max_output: u32,
    pub think: Think,
}

impl Request {
    pub fn prompt_tokens(&self) -> u32 {
        tokens(&self.instructions) + self.shared.as_deref().map_or(0, tokens) + tokens(&self.input)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    pub text: String,
    pub tokens: AiTokens,
}

pub trait Engine: Send + Sync {
    fn complete(&self, req: &Request, cancel: &AtomicBool) -> Result<Reply, Fail>;
}

pub type CredFn<'a> = Box<dyn Fn() -> Result<String, Fail> + Send + Sync + 'a>;

pub type Memo = Mutex<HashMap<(AiProviderId, String), Refused>>;

pub struct HttpEngine<'a> {
    pub net: &'a Net,
    pub provider: AiProviderId,
    pub cred: CredFn<'a>,
    pub endpoint: String,
    pub num_ctx: u32,
    pub facts: Facts,
    pub context: u32,
    pub memo: Option<&'a Memo>,
    pub route: Option<Value>,
    pub custom: Option<EndpointSpec>,
}

pub fn local_limits(provider: AiProviderId, custom: Option<&EndpointSpec>) -> bool {
    provider == AiProviderId::Ollama
        || (provider == AiProviderId::Custom && custom.is_some_and(|c| c.local))
}

pub const MAX_TEXT: usize = 4 * 1024 * 1024;

pub const OLLAMA_MAX_CTX: u32 = 32_768;

enum Tried {
    Done(Reply),
    Refused(Fail, Drop),
    Failed(Fail),
}

impl Engine for HttpEngine<'_> {
    fn complete(&self, req: &Request, cancel: &AtomicBool) -> Result<Reply, Fail> {
        if self.provider == AiProviderId::Custom && self.custom.is_none() {
            return Err(Fail::new(match (self.cred)() {
                Err(f) => f.failure,
                Ok(_) => AiFailure::NoCredentials,
            }));
        }
        let secret = (self.cred)()?;
        let base = reasoning::ladder(self.provider, &req.model, &self.facts.caps, req.think);
        let key = (self.provider, format!("{}|{}", self.endpoint, req.model));
        let known = self
            .memo
            .and_then(|m| lock(m).get(&key).cloned())
            .unwrap_or_default();
        let mut refused = known.clone();
        loop {
            let step = reasoning::without(&base, &refused)
                .into_iter()
                .next()
                .expect("a ladder always ends with a bare step");
            match self.attempt(req, &secret, &step, cancel) {
                Tried::Done(r) => {
                    if refused != known
                        && let Some(m) = self.memo
                    {
                        lock(m).insert(key, refused);
                    }
                    return Ok(r);
                }
                Tried::Refused(f, what) => {
                    let before = refused.clone();
                    match (what, &step.control) {
                        (Drop::Control, Some(c)) => refused.controls.push(c.clone()),
                        _ => refused.headroom = true,
                    }
                    if reasoning::without(&base, &refused).first() == Some(&step)
                        || refused == before
                    {
                        return Err(f);
                    }
                    log(&format!(
                        "{:?}: without its {} after {}",
                        self.provider,
                        if refused.headroom && !before.headroom {
                            "extra room"
                        } else {
                            "reasoning field"
                        },
                        f.detail.as_deref().unwrap_or("a refusal")
                    ));
                }
                Tried::Failed(f) => return Err(f),
            }
        }
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

fn sleep(d: Duration, cancel: &AtomicBool, poll: Duration) -> Result<(), Fail> {
    let end = Instant::now() + d;
    while Instant::now() < end {
        if cancel.load(Ordering::SeqCst) {
            return Err(Fail::new(AiFailure::Cancelled));
        }
        std::thread::sleep(poll.min(end - Instant::now()));
    }
    Ok(())
}

fn user_turns(req: &Request) -> Vec<Value> {
    let mut v = Vec::new();
    if let Some(s) = &req.shared {
        v.push(json!({"role": "user", "content": s}));
    }
    v.push(json!({"role": "user", "content": req.input}));
    v
}

fn refused(
    provider: AiProviderId,
    status: u16,
    body: &[u8],
    fail: &Fail,
    step: &Step,
) -> Option<Drop> {
    if step.headroom && fail.failure == AiFailure::ContextTooLong {
        return Some(Drop::Headroom);
    }
    if provider == AiProviderId::Openrouter
        && fail.failure == AiFailure::NoRoute
        && step.control.is_some()
        && String::from_utf8_lossy(body)
            .to_lowercase()
            .contains("requested parameters")
    {
        return Some(Drop::Control);
    }
    if !matches!(status, 400 | 422) || fail.failure != AiFailure::Unsupported {
        return None;
    }
    if step.control.is_none() && !step.headroom {
        return None;
    }
    let control = || {
        if step.control.is_some() {
            Drop::Control
        } else {
            Drop::Headroom
        }
    };
    if matches!(provider, AiProviderId::Openai | AiProviderId::Chatgpt) {
        let v: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
        return match v["error"]["param"].as_str() {
            Some(p) if p.starts_with("max_output") => step.headroom.then_some(Drop::Headroom),
            Some(p) if p.starts_with("reasoning") => {
                step.control.is_some().then_some(Drop::Control)
            }
            Some(_) => None,
            None if provider == AiProviderId::Chatgpt
                && step.control.is_some()
                && v.get("error").is_none()
                && v["detail"]
                    .as_str()
                    .is_some_and(|d| d.to_lowercase().contains("reasoning")) =>
            {
                Some(Drop::Control)
            }
            None => None,
        };
    }
    Some(control())
}

impl HttpEngine<'_> {
    fn attempt(&self, req: &Request, secret: &str, step: &Step, cancel: &AtomicBool) -> Tried {
        let http = self.http_request(req, secret, step);
        let (total, idle, first) = if local_limits(self.provider, self.custom.as_ref()) {
            (
                self.net.timeouts.ollama_total,
                self.net.timeouts.ollama_idle,
                self.net.timeouts.ollama_idle,
            )
        } else {
            (
                self.net.timeouts.total,
                self.net.timeouts.idle,
                self.net.timeouts.first_byte,
            )
        };
        let mut retried = false;
        loop {
            let mut stream = self.net.start_with(http.clone(), total, idle, first);
            if let Err(f) = stream.head(cancel) {
                return Tried::Failed(f);
            }
            if (200..300).contains(&stream.status) {
                if self.provider == AiProviderId::Custom
                    && stream
                        .header("content-type")
                        .is_some_and(|t| t.to_ascii_lowercase().contains("application/json"))
                {
                    return match stream
                        .body(cancel, MAX_TEXT)
                        .and_then(|b| read_json(self.custom.as_ref().map(|c| c.format), &b))
                    {
                        Ok(r) => Tried::Done(r),
                        Err(f) => Tried::Failed(f),
                    };
                }
                return match self.read(&mut stream, cancel) {
                    Ok(r) => Tried::Done(r),
                    Err(f) => Tried::Failed(f),
                };
            }
            let body = stream.body(cancel, 64 * 1024).unwrap_or_default();
            let fail = failures::from_http(self.provider, stream.status, &body);
            log(&format!(
                "{:?} answered {}",
                self.provider,
                fail.detail.as_deref().unwrap_or("")
            ));
            if let Some(what) = refused(self.provider, stream.status, &body, &fail, step) {
                return Tried::Refused(fail, what);
            }
            let wait = failures::retry_after(stream.status, stream.header("retry-after"), &body);
            match wait {
                Some(s) if !retried && Duration::from_secs(s) <= self.net.timeouts.retry_max => {
                    retried = true;
                    if let Err(f) = sleep(Duration::from_secs(s), cancel, self.net.timeouts.poll) {
                        return Tried::Failed(f);
                    }
                }
                _ => return Tried::Failed(fail),
            }
        }
    }

    fn cap(&self, req: &Request, step: &Step) -> u32 {
        let context = if self.provider == AiProviderId::Ollama {
            self.num_ctx.min(OLLAMA_MAX_CTX)
        } else {
            self.context
        };
        reasoning::cap(
            req.max_output,
            step,
            reasoning::headroom(req.think),
            self.facts.max_out,
            context,
            req.prompt_tokens(),
        )
    }

    fn http_request(&self, req: &Request, secret: &str, step: &Step) -> HttpReq {
        let e = &self.net.endpoints;
        let cap = self.cap(req, step);
        let effort = match &step.control {
            Some(Control::Effort(v)) => Some(v.clone()),
            _ => None,
        };
        match self.provider {
            AiProviderId::Anthropic => {
                let mut body = anthropic_body(req, cap);
                if let Some(v) = effort {
                    body["output_config"] = json!({"effort": v});
                }
                HttpReq::post(format!("{}/v1/messages", e.anthropic), Body::Json(body))
                    .header("x-api-key", secret)
                    .header("anthropic-version", "2023-06-01")
            }
            AiProviderId::Custom => {
                let spec = self.custom.as_ref().expect("complete checked the endpoint");
                let url = endpoint::request_url(spec.format, &spec.api);
                let req = match spec.format {
                    AiEndpointFormat::AnthropicMessages => {
                        HttpReq::post(url, Body::Json(anthropic_body(req, cap)))
                            .header("anthropic-version", "2023-06-01")
                    }
                    AiEndpointFormat::OpenaiChat => {
                        let input = match &req.shared {
                            Some(s) => format!("{s}\n\n{}", req.input),
                            None => req.input.clone(),
                        };
                        HttpReq::post(
                            url,
                            Body::Json(json!({
                                "model": req.model,
                                "messages": [
                                    {"role": "system", "content": req.instructions},
                                    {"role": "user", "content": input},
                                ],
                                "max_tokens": cap,
                                "stream": true,
                            })),
                        )
                    }
                };
                models::custom_auth(req, spec.format, secret)
            }
            AiProviderId::Openai => {
                let mut body = json!({
                    "model": req.model,
                    "instructions": req.instructions,
                    "input": user_turns(req),
                    "max_output_tokens": cap,
                    "store": false,
                    "stream": true,
                });
                if let Some(v) = effort {
                    body["reasoning"] = json!({"effort": v});
                }
                HttpReq::post(format!("{}/v1/responses", e.openai), Body::Json(body))
                    .header("authorization", format!("Bearer {secret}"))
            }
            AiProviderId::Chatgpt => {
                let mut body = json!({
                    "model": req.model,
                    "instructions": req.instructions,
                    "input": user_turns(req),
                    "store": false,
                    "stream": true,
                });
                if let Some(v) = effort {
                    body["reasoning"] = json!({"effort": v});
                }
                HttpReq::post(format!("{}/v1/responses", e.openai), Body::Json(body))
                    .header("authorization", format!("Bearer {secret}"))
            }
            AiProviderId::Gemini => {
                let mut parts = Vec::new();
                if let Some(s) = &req.shared {
                    parts.push(json!({"text": s}));
                }
                parts.push(json!({"text": req.input}));
                let mut config = json!({"maxOutputTokens": cap});
                match &step.control {
                    Some(Control::GeminiLevel(l)) => {
                        config["thinkingConfig"] = json!({"thinkingLevel": l});
                    }
                    Some(Control::GeminiBudget(b)) => {
                        config["thinkingConfig"] = json!({"thinkingBudget": b});
                    }
                    _ => {}
                }
                let body = json!({
                    "systemInstruction": {"parts": [{"text": req.instructions}]},
                    "contents": [{"role": "user", "parts": parts}],
                    "generationConfig": config,
                });
                let url = format!(
                    "{}/v1beta/models/{}:streamGenerateContent?alt=sse",
                    e.gemini,
                    enc(&req.model)
                );
                HttpReq::post(url, Body::Json(body)).header("x-goog-api-key", secret)
            }
            AiProviderId::Openrouter => {
                let mut messages = vec![json!({"role": "system", "content": req.instructions})];
                messages.extend(user_turns(req));
                let mut body = json!({
                    "model": req.model,
                    "messages": messages,
                    "max_tokens": cap,
                    "stream": true,
                    "usage": {"include": true},
                });
                let mut route = self.route.clone().unwrap_or_else(|| json!({}));
                if let Some(v) = effort {
                    body["reasoning"] = json!({"effort": v, "exclude": true});
                    if matches!(self.facts.caps, reasoning::Caps::Efforts { .. }) {
                        route["require_parameters"] = json!(true);
                    }
                }
                if route.as_object().is_some_and(|o| !o.is_empty()) {
                    body["provider"] = route;
                }
                HttpReq::post(
                    format!("{}/api/v1/chat/completions", e.openrouter),
                    Body::Json(body),
                )
                .header("authorization", format!("Bearer {secret}"))
                .header("x-title", "Kalem")
            }
            AiProviderId::Ollama => {
                let mut messages = vec![json!({"role": "system", "content": req.instructions})];
                messages.extend(user_turns(req));
                let mut body = json!({
                    "model": req.model,
                    "messages": messages,
                    "stream": true,
                    "options": {
                        "num_ctx": self.num_ctx.min(OLLAMA_MAX_CTX),
                        "num_predict": cap,
                    },
                });
                if let Some(Control::OllamaThink(v)) = &step.control {
                    body["think"] = v.clone();
                }
                HttpReq::post(format!("{}/api/chat", self.endpoint), Body::Json(body))
            }
        }
    }

    fn read(&self, stream: &mut Stream, cancel: &AtomicBool) -> Result<Reply, Fail> {
        let mut acc = Acc::default();
        let mut sse = Sse::default();
        let provider = self.provider;
        let format = self.custom.as_ref().map(|c| c.format);
        each_line(stream, cancel, |line| {
            if provider == AiProviderId::Ollama {
                if line.trim().is_empty() {
                    return Ok(false);
                }
                let v: Value = serde_json::from_str(line)
                    .map_err(|_| Fail::with(AiFailure::BadResponse, "not JSON"))?;
                ollama_line(&mut acc, &v)?;
                return Ok(acc.done);
            }
            let Some(ev) = sse.line(line) else {
                return Ok(false);
            };
            if ev.data == "[DONE]" {
                acc.done = true;
                return Ok(true);
            }
            let v: Value = serde_json::from_str(&ev.data)
                .map_err(|_| Fail::with(AiFailure::BadResponse, "not JSON"))?;
            match provider {
                AiProviderId::Anthropic => anthropic_event(&mut acc, &v)?,
                AiProviderId::Openai | AiProviderId::Chatgpt => responses_event(&mut acc, &v)?,
                AiProviderId::Gemini => gemini_event(&mut acc, &v)?,
                AiProviderId::Openrouter => chat_event(&mut acc, &v)?,
                AiProviderId::Custom => match format {
                    Some(AiEndpointFormat::AnthropicMessages) => anthropic_event(&mut acc, &v)?,
                    _ => chat_event(&mut acc, &v)?,
                },
                AiProviderId::Ollama => unreachable!(),
            }
            Ok(acc.done && provider != AiProviderId::Gemini)
        })?;
        let ended = acc.stop.is_some()
            && matches!(provider, AiProviderId::Openrouter | AiProviderId::Custom);
        if !acc.done && !ended {
            return Err(Fail::with(AiFailure::BadResponse, "the stream ended early"));
        }
        finish(acc, provider)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stop {
    End,
    Length,
}

#[derive(Default)]
struct Acc {
    text: String,
    tokens: AiTokens,
    done: bool,
    stop: Option<Stop>,
    reasoned: bool,
    over: bool,
}

impl Acc {
    fn push(&mut self, t: &str) {
        if self.text.len() + t.len() > MAX_TEXT {
            self.over = true;
            return;
        }
        self.text.push_str(t);
    }
}

fn finish(acc: Acc, provider: AiProviderId) -> Result<Reply, Fail> {
    if acc.over {
        return Err(Fail::with(
            AiFailure::BadResponse,
            "the answer is too large",
        ));
    }
    let orphan = matches!(provider, AiProviderId::Ollama | AiProviderId::Custom);
    let text = reasoning::strip_think(&acc.text, orphan).to_string();
    let empty = text.trim().is_empty();
    if acc.stop == Some(Stop::Length) {
        log(&format!(
            "reply cut by its cap ({} output tokens{})",
            acc.tokens.output,
            if empty { ", no answer" } else { "" }
        ));
        return Err(Fail::with(
            AiFailure::OutOfRoom,
            if empty {
                "the cap was reached while thinking"
            } else {
                "the cap was reached while answering"
            },
        ));
    }
    if empty && (acc.reasoned || acc.text.trim_start().starts_with("<think>")) {
        return Err(Fail::with(
            AiFailure::OutOfRoom,
            "only reasoning, no answer",
        ));
    }
    Ok(Reply {
        text,
        tokens: acc.tokens,
    })
}

fn n(v: &Value, path: &[&str]) -> u32 {
    let mut cur = v;
    for p in path {
        match cur.get(p) {
            Some(x) => cur = x,
            None => return 0,
        }
    }
    cur.as_u64().unwrap_or(0).min(u32::MAX as u64) as u32
}

fn s<'v>(v: &'v Value, path: &[&str]) -> Option<&'v str> {
    let mut cur = v;
    for p in path {
        cur = cur.get(p)?;
    }
    cur.as_str()
}

fn anthropic_event(acc: &mut Acc, v: &Value) -> Result<(), Fail> {
    match s(v, &["type"]).unwrap_or("") {
        "message_start" => {
            let u = &v["message"]["usage"];
            let cached = n(u, &["cache_read_input_tokens"]);
            acc.tokens.input =
                n(u, &["input_tokens"]) + n(u, &["cache_creation_input_tokens"]) + cached;
            acc.tokens.cached = cached;
            acc.tokens.output = n(u, &["output_tokens"]);
        }
        "content_block_start" => {
            if matches!(
                s(v, &["content_block", "type"]),
                Some("thinking" | "redacted_thinking")
            ) {
                acc.reasoned = true;
            }
        }
        "content_block_delta" => match s(v, &["delta", "type"]) {
            Some("text_delta") => acc.push(s(v, &["delta", "text"]).unwrap_or("")),
            Some("thinking_delta" | "signature_delta") => acc.reasoned = true,
            _ => {}
        },
        "message_delta" => {
            if v["usage"].get("output_tokens").is_some() {
                acc.tokens.output = n(v, &["usage", "output_tokens"]);
            }
            match s(v, &["delta", "stop_reason"]) {
                Some("max_tokens" | "model_context_window_exceeded") => {
                    acc.stop = Some(Stop::Length)
                }
                Some(_) => acc.stop = Some(Stop::End),
                None => {}
            }
        }
        "message_stop" => acc.done = true,
        "error" => return Err(failures::from_event(v)),
        _ => {}
    }
    Ok(())
}

fn responses_event(acc: &mut Acc, v: &Value) -> Result<(), Fail> {
    let kind = s(v, &["type"]).unwrap_or("");
    match kind {
        "response.output_text.delta" => acc.push(s(v, &["delta"]).unwrap_or("")),
        "response.completed" => {
            let u = &v["response"]["usage"];
            acc.tokens = AiTokens {
                input: n(u, &["input_tokens"]),
                output: n(u, &["output_tokens"]),
                cached: n(u, &["input_tokens_details", "cached_tokens"]),
            };
            acc.stop = Some(Stop::End);
            acc.done = true;
        }
        "response.failed" => {
            let r = &v["response"];
            return Err(failures::from_event(r));
        }
        "response.incomplete" => {
            let reason =
                s(v, &["response", "incomplete_details", "reason"]).unwrap_or("incomplete");
            if reason == "max_output_tokens" {
                acc.tokens.output = n(&v["response"]["usage"], &["output_tokens"]);
                acc.stop = Some(Stop::Length);
                acc.done = true;
                return Ok(());
            }
            return Err(Fail::with(AiFailure::BadResponse, reason));
        }
        "error" => return Err(failures::from_event(v)),
        _ if kind.starts_with("response.reasoning") => acc.reasoned = true,
        _ => {}
    }
    Ok(())
}

fn gemini_event(acc: &mut Acc, v: &Value) -> Result<(), Fail> {
    if v.get("error").is_some() {
        return Err(failures::from_event(v));
    }
    let cand = &v["candidates"][0];
    if let Some(parts) = cand["content"]["parts"].as_array() {
        for p in parts {
            if p.get("thought").and_then(Value::as_bool) == Some(true) {
                acc.reasoned = true;
            } else {
                acc.push(p.get("text").and_then(Value::as_str).unwrap_or(""));
            }
        }
    }
    if let Some(u) = v.get("usageMetadata") {
        acc.tokens = AiTokens {
            input: n(u, &["promptTokenCount"]),
            output: n(u, &["candidatesTokenCount"]) + n(u, &["thoughtsTokenCount"]),
            cached: n(u, &["cachedContentTokenCount"]),
        };
    }
    if let Some(r) = cand.get("finishReason").and_then(Value::as_str) {
        acc.stop = Some(if r == "MAX_TOKENS" {
            Stop::Length
        } else {
            Stop::End
        });
        acc.done = true;
    }
    Ok(())
}

fn chat_event(acc: &mut Acc, v: &Value) -> Result<(), Fail> {
    if v.get("error").is_some_and(|e| !e.is_null()) {
        return Err(failures::from_event(v));
    }
    let choice = &v["choices"][0];
    let delta = &choice["delta"];
    acc.push(&content_text(&delta["content"]));
    for k in ["reasoning", "reasoning_content"] {
        if s(delta, &[k]).is_some_and(|t| !t.is_empty()) {
            acc.reasoned = true;
        }
    }
    if delta["reasoning_details"]
        .as_array()
        .is_some_and(|a| !a.is_empty())
    {
        acc.reasoned = true;
    }
    match s(choice, &["finish_reason"]) {
        Some("length") => acc.stop = Some(Stop::Length),
        Some(r @ ("content_filter" | "error" | "abort")) => {
            return Err(Fail::with(AiFailure::BadResponse, cut_reason(r)));
        }
        Some(_) => acc.stop = acc.stop.or(Some(Stop::End)),
        None => {}
    }
    if let Some(u) = v.get("usage").filter(|u| u.is_object()) {
        acc.tokens = AiTokens {
            input: n(u, &["prompt_tokens"]),
            output: n(u, &["completion_tokens"]),
            cached: n(u, &["prompt_tokens_details", "cached_tokens"]),
        };
    }
    Ok(())
}

fn cut_reason(r: &str) -> String {
    format!("stopped by the server ({r})")
}

fn content_text(c: &Value) -> String {
    match c {
        Value::String(t) => t.clone(),
        Value::Number(n) => n.to_string(),
        Value::Array(parts) => parts
            .iter()
            .filter(|p| p.get("type").and_then(Value::as_str) == Some("text"))
            .filter_map(|p| p.get("text").and_then(Value::as_str))
            .collect(),
        _ => String::new(),
    }
}

fn anthropic_body(req: &Request, cap: u32) -> Value {
    let mut system = vec![json!({"type": "text", "text": req.instructions})];
    if let Some(s) = &req.shared {
        system.push(json!({
            "type": "text",
            "text": s,
            "cache_control": {"type": "ephemeral"}
        }));
    }
    json!({
        "model": req.model,
        "max_tokens": cap,
        "system": system,
        "messages": [{"role": "user", "content": req.input}],
        "stream": true,
    })
}

fn read_json(format: Option<AiEndpointFormat>, body: &[u8]) -> Result<Reply, Fail> {
    let v: Value =
        serde_json::from_slice(body).map_err(|_| Fail::with(AiFailure::BadResponse, "not JSON"))?;
    if v.get("error").is_some_and(|e| !e.is_null()) {
        return Err(failures::from_event(&v));
    }
    let mut acc = Acc::default();
    match format {
        Some(AiEndpointFormat::AnthropicMessages) => {
            for part in v["content"].as_array().into_iter().flatten() {
                match s(part, &["type"]) {
                    Some("text") => acc.push(s(part, &["text"]).unwrap_or("")),
                    Some("thinking" | "redacted_thinking") => acc.reasoned = true,
                    _ => {}
                }
            }
            let u = &v["usage"];
            let cached = n(u, &["cache_read_input_tokens"]);
            acc.tokens = AiTokens {
                input: n(u, &["input_tokens"]) + n(u, &["cache_creation_input_tokens"]) + cached,
                output: n(u, &["output_tokens"]),
                cached,
            };
            acc.stop = Some(match s(&v, &["stop_reason"]) {
                Some("max_tokens" | "model_context_window_exceeded") => Stop::Length,
                _ => Stop::End,
            });
        }
        _ => {
            let choice = &v["choices"][0];
            acc.push(&content_text(&choice["message"]["content"]));
            if s(&choice["message"], &["reasoning_content"]).is_some_and(|t| !t.is_empty()) {
                acc.reasoned = true;
            }
            let u = &v["usage"];
            acc.tokens = AiTokens {
                input: n(u, &["prompt_tokens"]),
                output: n(u, &["completion_tokens"]),
                cached: n(u, &["prompt_tokens_details", "cached_tokens"]),
            };
            acc.stop = Some(match s(choice, &["finish_reason"]) {
                Some("length") => Stop::Length,
                Some(r @ ("content_filter" | "error" | "abort")) => {
                    return Err(Fail::with(AiFailure::BadResponse, cut_reason(r)));
                }
                _ => Stop::End,
            });
        }
    }
    acc.done = true;
    finish(acc, AiProviderId::Custom)
}

fn ollama_line(acc: &mut Acc, v: &Value) -> Result<(), Fail> {
    if let Some(e) = v.get("error") {
        let msg = e.as_str().unwrap_or("").to_lowercase();
        if msg.contains("not found") {
            return Err(Fail::with(AiFailure::ModelNotFound, "model not found"));
        }
        return Err(failures::from_event(v));
    }
    acc.push(s(v, &["message", "content"]).unwrap_or(""));
    if s(v, &["message", "thinking"]).is_some_and(|t| !t.is_empty()) {
        acc.reasoned = true;
    }
    if v.get("done").and_then(Value::as_bool) == Some(true) {
        acc.tokens = AiTokens {
            input: n(v, &["prompt_eval_count"]),
            output: n(v, &["eval_count"]),
            cached: 0,
        };
        acc.stop = Some(if s(v, &["done_reason"]) == Some("length") {
            Stop::Length
        } else {
            Stop::End
        });
        acc.done = true;
    }
    Ok(())
}
