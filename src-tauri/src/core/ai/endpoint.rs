use super::model::AiEndpointFormat;
use super::settings::{AiFile, is_loopback};
use crate::core::{Error, Result};

pub const MAX_URL: usize = 2_048;
pub const MAX_NAME: usize = 40;
pub const MAX_KEY: usize = 1_280;

pub fn format_name(f: AiEndpointFormat) -> &'static str {
    match f {
        AiEndpointFormat::OpenaiChat => "openai_chat",
        AiEndpointFormat::AnthropicMessages => "anthropic_messages",
    }
}

pub fn format_of(s: &str) -> Option<AiEndpointFormat> {
    match s {
        "openai_chat" => Some(AiEndpointFormat::OpenaiChat),
        "anthropic_messages" => Some(AiEndpointFormat::AnthropicMessages),
        _ => None,
    }
}

pub fn parse_base_url(raw: &str) -> Result<String> {
    let bad = || {
        Error::Invalid(
            "the base URL must be http(s)://host[:port][/path] with no query, fragment or user name"
                .into(),
        )
    };
    let raw = raw.trim();
    if raw.is_empty() || raw.chars().count() > MAX_URL || raw.contains('@') {
        return Err(bad());
    }
    let url = reqwest::Url::parse(raw).map_err(|_| bad())?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || raw.contains('?')
        || raw.contains('#')
        || url.host_str().is_none_or(str::is_empty)
    {
        return Err(bad());
    }
    let s = url.as_str().trim_end_matches('/').to_string();
    if s.chars().count() > MAX_URL {
        return Err(bad());
    }
    Ok(s)
}

fn is_format_char(c: char) -> bool {
    matches!(c as u32,
        0x00AD | 0x0600..=0x0605 | 0x061C | 0x06DD | 0x070F | 0x0890..=0x0891 | 0x08E2
        | 0x180E | 0x200B..=0x200F | 0x202A..=0x202E | 0x2060..=0x2064 | 0x2066..=0x206F
        | 0xFEFF | 0xFFF9..=0xFFFB | 0x110BD | 0x110CD | 0x13430..=0x1343F
        | 0x1BCA0..=0x1BCA3 | 0x1D173..=0x1D17A | 0xE0001 | 0xE0020..=0xE007F)
}

pub fn parse_name(raw: &str) -> Result<String> {
    let name = raw.trim();
    if name.is_empty()
        || name.chars().count() > MAX_NAME
        || name.chars().any(|c| c.is_control() || is_format_char(c))
    {
        return Err(Error::Invalid(
            "the name is 1–40 characters with no control or format characters".into(),
        ));
    }
    Ok(name.to_string())
}

pub fn api_base(format: AiEndpointFormat, base_url: &str) -> String {
    let base = base_url.trim_end_matches('/');
    let (scheme_host, path) = split(base);
    match format {
        AiEndpointFormat::OpenaiChat => {
            let mut path = path.to_string();
            let mut explicit = false;
            for tail in ["/chat/completions", "/models"] {
                if let Some(p) = path.strip_suffix(tail) {
                    path = p.to_string();
                    explicit = true;
                    break;
                }
            }
            if path.is_empty() && !explicit {
                path = "/v1".into();
            }
            format!("{scheme_host}{path}")
        }
        AiEndpointFormat::AnthropicMessages => {
            let mut path = path;
            for tail in ["/v1/messages", "/v1/models", "/v1"] {
                if let Some(p) = path.strip_suffix(tail) {
                    path = p;
                    break;
                }
            }
            format!("{scheme_host}{path}")
        }
    }
}

fn split(url: &str) -> (&str, &str) {
    let after = url.find("://").map_or(0, |i| i + 3);
    match url[after..].find('/') {
        Some(i) => url.split_at(after + i),
        None => (url, ""),
    }
}

pub fn request_url(format: AiEndpointFormat, api: &str) -> String {
    match format {
        AiEndpointFormat::OpenaiChat => format!("{api}/chat/completions"),
        AiEndpointFormat::AnthropicMessages => format!("{api}/v1/messages"),
    }
}

pub fn list_url(format: AiEndpointFormat, api: &str) -> String {
    match format {
        AiEndpointFormat::OpenaiChat => format!("{api}/models"),
        AiEndpointFormat::AnthropicMessages => format!("{api}/v1/models?limit=1000"),
    }
}

pub fn origin(base_url: &str) -> Option<(String, String, u16)> {
    let u = reqwest::Url::parse(base_url).ok()?;
    Some((
        u.scheme().to_string(),
        u.host_str()?.to_ascii_lowercase(),
        u.port_or_known_default()?,
    ))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndpointSpec {
    pub id: String,
    pub api: String,
    pub format: AiEndpointFormat,
    pub local: bool,
}

pub fn spec(file: &AiFile) -> Option<EndpointSpec> {
    let e = file.endpoint()?;
    let format = format_of(&e.format)?;
    Some(EndpointSpec {
        id: e.id.clone(),
        api: api_base(format, &e.base_url),
        format,
        local: is_loopback(&e.base_url),
    })
}

pub fn key_user(id: &str) -> String {
    format!("custom:{id}")
}
