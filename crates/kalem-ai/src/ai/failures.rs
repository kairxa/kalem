use serde_json::Value;

use super::model::{AiFailure, AiProviderId};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fail {
    pub failure: AiFailure,
    pub detail: Option<String>,
}

impl Fail {
    pub fn new(failure: AiFailure) -> Self {
        Fail {
            failure,
            detail: None,
        }
    }
    pub fn with(failure: AiFailure, detail: impl Into<String>) -> Self {
        Fail {
            failure,
            detail: Some(detail.into()),
        }
    }
}

pub fn stops_build(f: AiFailure) -> bool {
    matches!(
        f,
        AiFailure::NoCredentials
            | AiFailure::AuthFailed
            | AiFailure::SigninExpired
            | AiFailure::PlanUsageDisabled
            | AiFailure::NotEligible
            | AiFailure::UsageLimit
            | AiFailure::ConsentRequired
            | AiFailure::NotAvailableYet
            | AiFailure::OutOfRoom
            | AiFailure::NoRoute
            | AiFailure::EndpointNotFound
    )
}

pub fn from_code(code: &str) -> Option<AiFailure> {
    use AiFailure::*;
    if code.starts_with("chatpass_v2_") {
        return Some(AuthFailed);
    }
    Some(match code {
        "subscription_sharing_user_not_eligible" => NotEligible,
        "subscription_sharing_usage_limit_exceeded" => UsageLimit,
        "subscription_sharing_usage_unavailable" | "subscription_sharing_user_unavailable" => {
            Unavailable
        }
        "subscription_sharing_unsupported_capability"
        | "subscription_sharing_route_not_supported" => Unsupported,
        "subscription_sharing_invalid_user" => AuthFailed,
        "insufficient_quota" | "billing_hard_limit_reached" => UsageLimit,
        "invalid_api_key" | "invalid_authentication" => AuthFailed,
        "model_not_found" => ModelNotFound,
        "context_length_exceeded" | "string_above_max_length" => ContextTooLong,
        "exceed_context_size_error" => ContextTooLong,
        "NotFoundError" => ModelNotFound,
        "rate_limit_exceeded" => RateLimited,
        "server_error" => Unavailable,
        "overloaded_error" | "api_error" => Unavailable,
        "authentication_error" | "permission_error" => AuthFailed,
        "rate_limit_error" => RateLimited,
        "not_found_error" => ModelNotFound,
        "request_too_large" => ContextTooLong,
        "billing_error" => UsageLimit,
        "RESOURCE_EXHAUSTED" => RateLimited,
        "UNAUTHENTICATED" | "PERMISSION_DENIED" => AuthFailed,
        "NOT_FOUND" => ModelNotFound,
        "UNAVAILABLE" | "INTERNAL" => Unavailable,
        "DEADLINE_EXCEEDED" => Timeout,
        _ => return None,
    })
}

pub fn code_of(v: &Value) -> Option<String> {
    let err = v.get("error").filter(|e| !e.is_null()).unwrap_or(v);
    for key in ["code", "type", "status"] {
        if let Some(s) = err.get(key).and_then(Value::as_str)
            && !s.is_empty()
            && s != "error"
            && s.len() <= 64
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b':' | b'-'))
        {
            return Some(s.to_string());
        }
    }
    None
}

fn message_of(v: &Value) -> String {
    match v.get("error") {
        Some(Value::String(s)) => s.clone(),
        Some(e) => e
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        None => v
            .get("message")
            .or_else(|| v.get("detail"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
    }
}

pub fn from_http(provider: AiProviderId, status: u16, body: &[u8]) -> Fail {
    use AiFailure::*;
    let v: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let code = code_of(&v);
    let msg = message_of(&v).to_lowercase();
    let detail = match &code {
        Some(c) => format!("HTTP {status} {c}"),
        None => format!("HTTP {status}"),
    };
    let by_code = code.as_deref().and_then(from_code);
    if provider == AiProviderId::Custom {
        if (300..400).contains(&status) {
            return Fail::with(EndpointNotFound, detail);
        }
        if matches!(status, 404 | 405) && matches!(by_code, None | Some(ModelNotFound)) {
            let said = match v.get("error") {
                Some(Value::String(s)) => s.to_lowercase(),
                Some(e) => e
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_lowercase(),
                None => v
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_lowercase(),
            };
            let model = said.contains("model")
                && (said.contains("not found") || said.contains("does not exist"));
            return Fail::with(
                if model {
                    ModelNotFound
                } else {
                    EndpointNotFound
                },
                detail,
            );
        }
    }
    let by_text = if provider == AiProviderId::Openrouter
        && (msg.contains("no allowed providers")
            || msg.contains("data policy")
            || msg.contains("requested parameters")
            || (msg.contains("no endpoints found") && msg.contains("matching")))
    {
        Some(NoRoute)
    } else if (provider == AiProviderId::Openrouter && msg.contains("no endpoints found"))
        || (msg.contains("not found") && provider == AiProviderId::Ollama)
    {
        Some(ModelNotFound)
    } else if msg.contains("prompt is too long")
        || msg.contains("context length")
        || msg.contains("context size")
        || msg.contains("maximum context")
    {
        Some(ContextTooLong)
    } else if msg.contains("api key not valid") {
        Some(AuthFailed)
    } else {
        None
    };
    let by_status = match status {
        401 | 403 => AuthFailed,
        402 => UsageLimit,
        404 => ModelNotFound,
        408 => Timeout,
        413 => ContextTooLong,
        429 => RateLimited,
        500..=599 => Unavailable,
        _ => Unsupported,
    };
    Fail::with(by_code.or(by_text).unwrap_or(by_status), detail)
}

pub fn from_event(v: &Value) -> Fail {
    let code = code_of(v);
    let failure = code
        .as_deref()
        .and_then(from_code)
        .unwrap_or(AiFailure::Unavailable);
    match code {
        Some(c) => Fail::with(failure, c),
        None => Fail::new(failure),
    }
}

pub fn retry_after(status: u16, header: Option<&str>, body: &[u8]) -> Option<u64> {
    let overloaded = std::str::from_utf8(body).is_ok_and(|b| b.contains("overloaded_error"));
    if !(matches!(status, 429 | 503 | 529) || overloaded) {
        return None;
    }
    header?.trim().parse::<u64>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stopping_failures() {
        assert!(stops_build(AiFailure::UsageLimit));
        assert!(!stops_build(AiFailure::BadResponse));
        assert!(!stops_build(AiFailure::RateLimited));
    }

    #[test]
    fn retry_rule() {
        assert_eq!(retry_after(429, Some("1"), b""), Some(1));
        assert_eq!(retry_after(400, Some("1"), b""), None);
        assert_eq!(retry_after(429, None, b""), None);
        assert_eq!(
            retry_after(500, Some("2"), br#"{"error":{"type":"overloaded_error"}}"#),
            Some(2)
        );
    }
}
