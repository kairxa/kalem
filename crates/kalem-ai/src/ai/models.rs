use std::sync::LazyLock;

use serde::Deserialize;
use serde_json::Value;

use super::endpoint::{self, EndpointSpec};
use super::failures::Fail;
use super::http::{HttpReq, Net};
use super::model::AiEndpointFormat;
use super::model::{
    AiCustomModel, AiFailure, AiModel, AiModelList, AiModelSource, AiOpenrouterHost, AiProviderId,
};
use super::reasoning::{self, Caps, Facts};

pub const DEFAULT_CONTEXT: u32 = 32_000;
pub const LOCAL_CONTEXT: u32 = 8_192;
pub const MAX_CUSTOM_ROWS: usize = 2_000;

#[derive(Debug, Clone, Deserialize)]
pub struct CatRow {
    pub provider: AiProviderId,
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub prefix: Option<String>,
    pub label: String,
    pub context: u32,
    #[serde(default)]
    pub usd_in: Option<f64>,
    #[serde(default)]
    pub usd_out: Option<f64>,
    #[serde(default)]
    pub max_output: Option<u32>,
    #[serde(default)]
    pub efforts: Option<Vec<String>>,
}

#[derive(Deserialize)]
struct CatFile {
    models: Vec<CatRow>,
}

pub const CATALOGUE_JSON: &str = include_str!("../../../../src-tauri/resources/ai/models.v1.json");

static CATALOGUE: LazyLock<Vec<CatRow>> = LazyLock::new(|| {
    serde_json::from_str::<CatFile>(CATALOGUE_JSON)
        .expect("resources/ai/models.v1.json is valid")
        .models
});

pub fn catalogue() -> &'static [CatRow] {
    &CATALOGUE
}

pub fn lookup(provider: AiProviderId, model: &str) -> Option<&'static CatRow> {
    let rows = || catalogue().iter().filter(move |r| r.provider == provider);
    let base = model.split(':').next().unwrap_or(model);
    rows()
        .find(|r| r.id.as_deref() == Some(model))
        .or_else(|| rows().find(|r| r.id.as_deref() == Some(base)))
        .or_else(|| rows().find(|r| r.prefix.as_deref().is_some_and(|p| model.starts_with(p))))
}

pub fn catalogue_list(provider: AiProviderId) -> Vec<AiModel> {
    catalogue()
        .iter()
        .filter(|r| r.provider == provider)
        .filter_map(|r| {
            Some(AiModel {
                id: r.id.clone()?,
                label: r.label.clone(),
                context: Some(r.context),
                source: AiModelSource::Catalogue,
            })
        })
        .collect()
}

pub fn context_of(
    provider: AiProviderId,
    model: &str,
    listed: Option<u32>,
    custom: &[AiCustomModel],
) -> u32 {
    context_or(provider, model, listed, custom, DEFAULT_CONTEXT)
}

pub fn context_or(
    provider: AiProviderId,
    model: &str,
    listed: Option<u32>,
    custom: &[AiCustomModel],
    default: u32,
) -> u32 {
    listed
        .or_else(|| lookup(provider, model).map(|r| r.context))
        .or_else(|| {
            custom
                .iter()
                .find(|c| c.provider == provider && c.id == model)
                .and_then(|c| c.context)
        })
        .unwrap_or(default)
}

pub fn price(provider: AiProviderId, model: &str) -> Option<(f64, f64)> {
    let r = lookup(provider, model)?;
    Some((r.usd_in?, r.usd_out?))
}

pub fn list_request(
    net: &Net,
    provider: AiProviderId,
    secret: &str,
    endpoint: &str,
    custom: Option<&EndpointSpec>,
) -> HttpReq {
    let e = &net.endpoints;
    match provider {
        AiProviderId::Custom => {
            let spec = custom.expect("the caller checked an endpoint is saved");
            let mut req = HttpReq::get(endpoint::list_url(spec.format, &spec.api));
            if spec.format == AiEndpointFormat::AnthropicMessages {
                req = req.header("anthropic-version", "2023-06-01");
            }
            custom_auth(req, spec.format, secret)
        }
        AiProviderId::Anthropic => HttpReq::get(format!("{}/v1/models", e.anthropic))
            .header("x-api-key", secret)
            .header("anthropic-version", "2023-06-01"),
        AiProviderId::Openai | AiProviderId::Chatgpt => {
            HttpReq::get(format!("{}/v1/models", e.openai))
                .header("authorization", format!("Bearer {secret}"))
        }
        AiProviderId::Gemini => HttpReq::get(format!("{}/v1beta/models?pageSize=1000", e.gemini))
            .header("x-goog-api-key", secret),
        AiProviderId::Openrouter => HttpReq::get(format!("{}/api/v1/models", e.openrouter))
            .header("authorization", format!("Bearer {secret}"))
            .header("x-title", "Kalem"),
        AiProviderId::Ollama => HttpReq::get(format!("{endpoint}/api/tags")),
    }
}

pub fn custom_auth(req: HttpReq, format: AiEndpointFormat, secret: &str) -> HttpReq {
    if secret.is_empty() {
        return req;
    }
    let req = req.header("authorization", format!("Bearer {secret}"));
    match format {
        AiEndpointFormat::AnthropicMessages => req.header("x-api-key", secret),
        AiEndpointFormat::OpenaiChat => req,
    }
}

fn custom_row(id: &str) -> bool {
    const NOT_TEXT: &[&str] = &["embed", "rerank", "whisper", "tts", "moderation"];
    !id.trim().is_empty()
        && id.chars().count() <= 200
        && !id.chars().any(char::is_control)
        && !NOT_TEXT.iter().any(|w| id.to_lowercase().contains(w))
}

fn str_at<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str).filter(|s| !s.is_empty())
}

fn u32_at(v: &Value, key: &str) -> Option<u32> {
    v.get(key)
        .and_then(Value::as_u64)
        .map(|n| n.min(u32::MAX as u64) as u32)
}

fn openai_text_model(id: &str) -> bool {
    const NOT_TEXT: &[&str] = &[
        "embedding",
        "tts",
        "whisper",
        "dall-e",
        "moderation",
        "transcribe",
        "realtime",
        "audio",
        "image",
        "search",
        "davinci",
        "babbage",
        "sora",
    ];
    !NOT_TEXT.iter().any(|w| id.contains(w))
}

pub fn parse_list(provider: AiProviderId, payload: &Value) -> Result<Vec<AiModel>, Fail> {
    let bad = || Fail::with(AiFailure::BadResponse, "unexpected model list");
    let items = match provider {
        AiProviderId::Chatgpt | AiProviderId::Gemini | AiProviderId::Ollama => {
            payload.get("models")
        }
        _ => payload.get("data"),
    }
    .and_then(Value::as_array)
    .ok_or_else(bad)?;
    let mut out = Vec::new();
    for m in items {
        let row = match provider {
            AiProviderId::Anthropic => str_at(m, "id").map(|id| {
                (
                    id,
                    str_at(m, "display_name").unwrap_or(id),
                    u32_at(m, "max_input_tokens"),
                )
            }),
            AiProviderId::Openai => str_at(m, "id")
                .filter(|id| openai_text_model(id))
                .map(|id| (id, id, None)),
            AiProviderId::Chatgpt => str_at(m, "slug")
                .filter(|_| str_at(m, "visibility") == Some("list"))
                .map(|id| {
                    (
                        id,
                        str_at(m, "display_name").unwrap_or(id),
                        u32_at(m, "context_window"),
                    )
                }),
            AiProviderId::Gemini => {
                let generates = m
                    .get("supportedGenerationMethods")
                    .and_then(Value::as_array)
                    .is_some_and(|a| a.iter().any(|x| x == "generateContent"));
                str_at(m, "name").filter(|_| generates).map(|name| {
                    let id = name.strip_prefix("models/").unwrap_or(name);
                    (
                        id,
                        str_at(m, "displayName").unwrap_or(id),
                        u32_at(m, "inputTokenLimit"),
                    )
                })
            }
            AiProviderId::Openrouter => str_at(m, "id").map(|id| {
                (
                    id,
                    str_at(m, "name").unwrap_or(id),
                    u32_at(m, "context_length"),
                )
            }),
            AiProviderId::Ollama => str_at(m, "name").map(|id| (id, id, None)),
            AiProviderId::Custom => str_at(m, "id").filter(|id| custom_row(id)).map(|id| {
                (
                    id,
                    str_at(m, "name")
                        .or_else(|| str_at(m, "display_name"))
                        .unwrap_or(id),
                    [
                        "context_length",
                        "context_window",
                        "max_model_len",
                        "max_context_length",
                        "max_input_tokens",
                    ]
                    .iter()
                    .find_map(|k| u32_at(m, k))
                    .filter(|n| *n > 0),
                )
            }),
        };
        if let Some((id, label, context)) = row {
            out.push(AiModel {
                id: id.to_string(),
                label: label.to_string(),
                context: context.or_else(|| lookup(provider, id).map(|r| r.context)),
                source: AiModelSource::Provider,
            });
        }
    }
    if provider == AiProviderId::Openai {
        out.sort_by(|a, b| a.id.cmp(&b.id));
    }
    if provider == AiProviderId::Custom {
        out.truncate(MAX_CUSTOM_ROWS);
    }
    Ok(out)
}

pub fn parse_facts(provider: AiProviderId, payload: &Value) -> Vec<(String, Facts)> {
    let key = match provider {
        AiProviderId::Gemini => "models",
        AiProviderId::Anthropic | AiProviderId::Openrouter => "data",
        _ => return Vec::new(),
    };
    let Some(items) = payload.get(key).and_then(Value::as_array) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|m| {
            Some(match provider {
                AiProviderId::Openrouter => (
                    str_at(m, "id")?.to_string(),
                    Facts {
                        caps: reasoning::openrouter_caps(m),
                        max_out: m
                            .get("top_provider")
                            .and_then(|t| u32_at(t, "max_completion_tokens")),
                        price: openrouter_price(m),
                    },
                ),
                AiProviderId::Anthropic => (
                    str_at(m, "id")?.to_string(),
                    Facts {
                        caps: reasoning::anthropic_caps(m),
                        max_out: u32_at(m, "max_tokens"),
                        price: None,
                    },
                ),
                _ => {
                    let name = str_at(m, "name")?;
                    (
                        name.strip_prefix("models/").unwrap_or(name).to_string(),
                        Facts {
                            caps: reasoning::gemini_caps(m),
                            max_out: u32_at(m, "outputTokenLimit"),
                            price: None,
                        },
                    )
                }
            })
        })
        .collect()
}

pub fn catalogue_facts(provider: AiProviderId, model: &str) -> Facts {
    let Some(r) = lookup(provider, model) else {
        return Facts::default();
    };
    Facts {
        caps: match &r.efforts {
            Some(v) if v.is_empty() => Caps::None,
            Some(v) => Caps::Efforts {
                values: Some(v.clone()),
                mandatory: !v.iter().any(|e| e == "none"),
            },
            None => Caps::Unknown,
        },
        max_out: r.max_output,
        price: None,
    }
}

fn openrouter_price(m: &Value) -> Option<(f64, f64)> {
    let per = |k: &str| -> Option<f64> {
        let v = m.get("pricing")?.get(k)?;
        let n = v
            .as_str()
            .map_or_else(|| v.as_f64(), |s| s.trim().parse().ok())?;
        (n.is_finite() && n >= 0.0).then_some(n * 1_000_000.0)
    };
    Some((per("prompt")?, per("completion")?))
}

pub fn ollama_caps(v: &Value) -> Caps {
    match v.get("capabilities").and_then(Value::as_array) {
        Some(a) if a.iter().any(|c| c == "thinking") => Caps::Efforts {
            values: None,
            mandatory: false,
        },
        Some(_) => Caps::None,
        None => Caps::Unknown,
    }
}

pub fn hosts_request(net: &Net, model: &str) -> HttpReq {
    let path: String = model
        .split('/')
        .map(super::http::enc)
        .collect::<Vec<_>>()
        .join("/");
    HttpReq::get(format!(
        "{}/api/v1/models/{path}/endpoints",
        net.endpoints.openrouter
    ))
    .header("x-title", "Kalem")
}

pub fn zdr_request(net: &Net) -> HttpReq {
    HttpReq::get(format!("{}/api/v1/endpoints/zdr", net.endpoints.openrouter))
        .header("x-title", "Kalem")
}

pub fn parse_zdr(payload: &Value, model: &str) -> Option<std::collections::HashSet<String>> {
    let items = payload.get("data")?.as_array()?;
    Some(
        items
            .iter()
            .filter(|e| str_at(e, "model_id") == Some(model))
            .filter_map(|e| str_at(e, "tag")?.split('/').next().map(String::from))
            .filter(|h| !h.is_empty())
            .collect(),
    )
}

pub fn parse_hosts(
    payload: &Value,
    zdr: Option<&std::collections::HashSet<String>>,
) -> Result<Vec<AiOpenrouterHost>, Fail> {
    let items = payload["data"]["endpoints"]
        .as_array()
        .ok_or_else(|| Fail::with(AiFailure::BadResponse, "unexpected host list"))?;
    let mut out: Vec<AiOpenrouterHost> = Vec::new();
    for e in items {
        let Some(host) = str_at(e, "tag")
            .and_then(|t| t.split('/').next())
            .filter(|h| !h.is_empty())
        else {
            continue;
        };
        if out.iter().any(|h| h.host == host) {
            continue;
        }
        out.push(AiOpenrouterHost {
            host: host.to_string(),
            label: str_at(e, "provider_name").unwrap_or(host).to_string(),
            zdr: zdr.is_some_and(|z| z.contains(host)),
        });
    }
    Ok(out)
}

pub fn assemble(
    provider: AiProviderId,
    fetched: Result<Vec<AiModel>, Fail>,
    custom: &[AiCustomModel],
) -> AiModelList {
    let (mut models, failure) = match fetched {
        Ok(list) => (list, None),
        Err(f) => (catalogue_list(provider), Some(f.failure)),
    };
    for c in custom.iter().filter(|c| c.provider == provider) {
        if models.iter().any(|m| m.id == c.id) {
            continue;
        }
        models.push(AiModel {
            id: c.id.clone(),
            label: c.id.clone(),
            context: c.context,
            source: AiModelSource::Custom,
        });
    }
    AiModelList {
        provider,
        models,
        failure,
    }
}
