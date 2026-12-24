use url::Url;

pub const RESERVED_SLUGS: &[&str] = &[
    "www",
    "api",
    "app",
    "studio",
    "admin",
    "report",
    "mail",
    "sync",
    "fonts",
    "assets",
    "_kalem",
    "_assets",
    "static",
    "cdn",
    "status",
    "help",
    "docs",
    "support",
    "billing",
    "auth",
    "login",
    "logout",
    "account",
    "kalem",
    "kalemink",
    "kalempage",
    "kalemsync",
    "kalempublish",
    "kalemstudio",
    "kalemapp",
    "kalemsupport",
    "kalemofficial",
    "officialkalem",
    "kalemid",
    "kalemadmin",
    "kalemteam",
    "kalemhelp",
    "read",
    "discover",
    "shelf",
    "library",
    "browse",
    "explore",
    "search",
    "directory",
    "catalog",
    "catalogue",
    "books",
    "novels",
    "manga",
    "comics",
    "webtoon",
    "webtoons",
    "stories",
    "serials",
    "authors",
    "creators",
    "reader",
    "readers",
    "reading",
    "feed",
    "rss",
    "sitemap",
    "robots",
    "official",
    "staff",
    "team",
    "mod",
    "moderator",
    "moderation",
    "trust",
    "safety",
    "abuse",
    "security",
    "legal",
    "privacy",
    "terms",
    "tos",
    "dmca",
    "copyright",
    "pse",
    "komdigi",
    "verify",
    "verified",
    "blog",
    "news",
    "press",
    "about",
    "contact",
    "careers",
    "community",
    "forum",
    "changelog",
    "pricing",
    "plans",
    "checkout",
    "pay",
    "payment",
    "payments",
    "subscribe",
    "upgrade",
    "store",
    "shop",
    "voucher",
    "vouchers",
    "gift",
    "oauth",
    "sso",
    "signin",
    "signup",
    "register",
    "reset",
    "invite",
    "mobile",
    "ios",
    "android",
    "download",
    "desktop",
    "well-known",
    "staging",
    "staging-edge",
    "stage",
    "dev",
    "devel",
    "beta",
    "alpha",
    "test",
    "testing",
    "sandbox",
    "demo",
    "preview",
    "internal",
    "ops",
    "metrics",
    "telemetry",
    "edge",
    "origin",
    "media",
    "img",
    "image",
    "images",
    "files",
    "upload",
    "uploads",
    "ftp",
    "smtp",
    "imap",
    "pop",
    "pop3",
    "webmail",
    "ns1",
    "ns2",
    "dns",
    "vpn",
    "proxy",
    "root",
    "system",
    "null",
    "undefined",
    "localhost",
    "example",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlugError {
    InvalidSyntax,
    PunycodeForbidden,
    Reserved,
    DisallowedPattern,
}

#[must_use]
pub fn is_reserved_slug(slug: &str) -> bool {
    RESERVED_SLUGS.contains(&slug)
}

pub fn validate_site_slug_syntax(slug: &str) -> Result<(), SlugError> {
    let b = slug.as_bytes();
    if b.len() < 3 || b.len() > 40 {
        return Err(SlugError::InvalidSyntax);
    }
    if !is_lower_alnum(b[0]) || !is_lower_alnum(b[b.len() - 1]) {
        return Err(SlugError::InvalidSyntax);
    }
    if !b.iter().all(|&c| is_lower_alnum(c) || c == b'-') {
        return Err(SlugError::InvalidSyntax);
    }
    if slug.starts_with("xn--") {
        return Err(SlugError::PunycodeForbidden);
    }
    Ok(())
}

pub fn validate_new_site_slug(slug: &str) -> Result<(), SlugError> {
    validate_site_slug_syntax(slug)?;
    if is_reserved_slug(slug) {
        return Err(SlugError::Reserved);
    }
    if slug.starts_with("kalem-")
        || slug.ends_with("-kalem")
        || slug.contains("-kalem-")
        || slug.contains("--")
    {
        return Err(SlugError::DisallowedPattern);
    }
    Ok(())
}

#[must_use]
pub fn validate_node_slug(slug: &str) -> bool {
    let b = slug.as_bytes();
    if b.is_empty() || b.len() > 80 {
        return false;
    }
    if !is_lower_alnum(b[0]) || !is_lower_alnum(b[b.len() - 1]) {
        return false;
    }
    b.iter().all(|&c| is_lower_alnum(c) || c == b'-')
}

#[must_use]
pub fn validate_node_id(id: &str) -> bool {
    let b = id.as_bytes();
    !b.is_empty()
        && b.len() <= 64
        && b.iter()
            .all(|&c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
}

#[must_use]
pub fn validate_base32_id(id: &str) -> bool {
    let b = id.as_bytes();
    if b.len() != 26 {
        return false;
    }
    let prefix_ok = b[..25]
        .iter()
        .all(|&c| matches!(c, b'a'..=b'z' | b'2'..=b'7'));
    let last_ok = matches!(b[25], b'a' | b'e' | b'i' | b'm' | b'q' | b'u' | b'y' | b'4');
    prefix_ok && last_ok
}

#[must_use]
pub fn validate_sha256_hex(hash: &str) -> bool {
    hash.len() == 64 && hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

#[must_use]
pub fn is_valid_strict_https_url(value: &str) -> bool {
    if value.is_empty() || value.len() > 2048 {
        return false;
    }
    let Some(after_scheme) = value.strip_prefix("https://") else {
        return false;
    };
    if value.bytes().any(|b| b <= 0x20 || b == 0x7f || b == b'\\') {
        return false;
    }
    let authority_end = after_scheme
        .find(['/', '?', '#'])
        .unwrap_or(after_scheme.len());
    let authority = &after_scheme[..authority_end];
    if authority.is_empty() || authority.contains('@') {
        return false;
    }
    let Ok(parsed) = Url::parse(value) else {
        return false;
    };
    if parsed.scheme() != "https" {
        return false;
    }
    let Some(host) = parsed.host_str() else {
        return false;
    };
    if host.is_empty() || !parsed.username().is_empty() || parsed.password().is_some() {
        return false;
    }
    let parsed_host_port = match parsed.port() {
        Some(port) => format!("{host}:{port}"),
        None => host.to_string(),
    };
    parsed_host_port.eq_ignore_ascii_case(authority)
}

#[must_use]
pub fn normalize_lang_tag(raw: &str) -> Option<String> {
    let trimmed = raw.trim().replace('_', "-");
    if trimmed.is_empty() {
        return None;
    }
    let mut parts = trimmed.split('-');
    let primary = parts.next()?.to_ascii_lowercase();
    if primary.len() < 2 || primary.len() > 3 || !primary.bytes().all(|b| b.is_ascii_lowercase()) {
        return None;
    }
    let mut out = primary;
    for sub in parts {
        if sub.len() < 2 || sub.len() > 8 || !sub.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return None;
        }
        out.push('-');
        out.push_str(sub);
    }
    Some(out)
}

#[must_use]
pub fn suggest_slug_from_title(title: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = true;
    for ch in title.chars() {
        let lower = ch.to_ascii_lowercase();
        if lower.is_ascii_lowercase() || lower.is_ascii_digit() {
            out.push(lower);
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.len() > 40 {
        out.truncate(40);
        while out.ends_with('-') {
            out.pop();
        }
    }
    if validate_new_site_slug(&out).is_ok() {
        return out;
    }
    let candidate = if out.len() >= 3 && out.len() <= 35 {
        let with_suffix = format!("{out}-book");
        if validate_new_site_slug(&with_suffix).is_ok() {
            return with_suffix;
        }
        String::new()
    } else {
        String::new()
    };
    if !candidate.is_empty() {
        return candidate;
    }
    "my-book".to_string()
}

#[must_use]
pub fn slugify_node_title(title: &str, fallback: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = true;
    for ch in title.chars() {
        let lower = ch.to_ascii_lowercase();
        if lower.is_ascii_lowercase() || lower.is_ascii_digit() {
            out.push(lower);
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.len() > 80 {
        out.truncate(80);
        while out.ends_with('-') {
            out.pop();
        }
    }
    if validate_node_slug(&out) {
        return out;
    }
    let clean_fb: String = fallback
        .chars()
        .map(|c| c.to_ascii_lowercase())
        .filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '-')
        .take(80)
        .collect();
    let trimmed_fb = clean_fb.trim_matches('-');
    if validate_node_slug(trimmed_fb) {
        trimmed_fb.to_string()
    } else {
        "chapter".to_string()
    }
}

fn is_lower_alnum(b: u8) -> bool {
    b.is_ascii_lowercase() || b.is_ascii_digit()
}
