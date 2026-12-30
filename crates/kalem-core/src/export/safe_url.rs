use url::Url;

pub fn normalize_safe_url(raw: &str) -> Option<String> {
    if raw.chars().any(|c| (c as u32) < 0x20 || (c as u32) == 0x7f) {
        return None;
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let parsed = Url::parse(trimmed).ok()?;
    match parsed.scheme() {
        "http" | "https" | "mailto" => {
            let s = parsed.as_str();
            if s.strip_suffix('/') == Some(trimmed) {
                Some(trimmed.to_string())
            } else {
                Some(s.to_string())
            }
        }
        _ => None,
    }
}

pub fn is_safe_url(raw: &str) -> bool {
    normalize_safe_url(raw).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allows_only_http_https_mailto_without_controls() {
        assert_eq!(
            normalize_safe_url("https://example.com/a?b=1").as_deref(),
            Some("https://example.com/a?b=1")
        );
        assert_eq!(
            normalize_safe_url("http://example.org").as_deref(),
            Some("http://example.org")
        );
        assert_eq!(
            normalize_safe_url("mailto:writer@example.com").as_deref(),
            Some("mailto:writer@example.com")
        );
        for bad in [
            "javascript:alert(1)",
            "JavaScript:alert(1)",
            "java\tscript:alert(1)",
            "vbscript:msgbox(1)",
            "data:text/html,<script>",
            "file:///etc/passwd",
            "ftp://example.com/a",
            "https://example.com/a\nb",
            "/relative/path",
            "",
        ] {
            assert_eq!(normalize_safe_url(bad), None, "{bad:?}");
        }
    }
}
