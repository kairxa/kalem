use kalem_net::browser::strict;

#[must_use]
pub fn check_studio_handoff(url: &str, allowed_host: &str) -> bool {
    let Some(authority) = strict(url) else {
        return false;
    };
    if authority != allowed_host || url.contains('#') {
        return false;
    }
    let expected_prefix = format!("https://{allowed_host}/auth/callback?code=");
    let Some(code) = url.strip_prefix(&expected_prefix) else {
        return false;
    };
    !code.is_empty()
        && code.len() <= 256
        && code
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

#[must_use]
pub fn check_published_site(url: &str, slug: &str, custom_domain: Option<&str>) -> bool {
    let Some(authority) = strict(url) else {
        return false;
    };
    if kalem_publish_client::slug::validate_site_slug_syntax(slug).is_err() {
        return false;
    }
    let default_host = format!("{slug}.kalem.page");
    if authority == default_host {
        return true;
    }
    if let Some(domain) = custom_domain {
        let clean = domain.trim();
        if !clean.is_empty()
            && clean.is_ascii()
            && !clean.bytes().any(|b| {
                b.is_ascii_uppercase() || b == b'@' || b == b':' || b == b'/' || b == b'\\'
            })
            && authority == clean
        {
            return true;
        }
    }
    false
}

#[cfg(any(test, not(target_os = "android")))]
#[must_use]
pub fn check_publish_connect(url: &str, allowed_host: &str) -> bool {
    let Some(authority) = strict(url) else {
        return false;
    };
    if authority != allowed_host || url.contains('#') {
        return false;
    }
    let expected_prefix = format!("https://{allowed_host}/publish/connect?");
    url.starts_with(&expected_prefix)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn studio_handoff_pins_exact_host_path_and_single_code_param() {
        assert!(check_studio_handoff(
            "https://studio.kalem.ink/auth/callback?code=Abc_123-xyz",
            "studio.kalem.ink"
        ));
        for bad in [
            "http://studio.kalem.ink/auth/callback?code=abc",
            "https://studio.kalem.ink/auth/callback?code=abc&next=https://evil.example",
            "https://studio.kalem.ink/auth/callback?code=abc#frag",
            "https://studio.kalem.ink:443/auth/callback?code=abc",
            "https://evil.studio.kalem.ink/auth/callback?code=abc",
            "https://studio.kalem.ink/other?code=abc",
            "https://studio.kalem.ink/auth/callback?code=",
            "https://studio.kalem.ink@evil.example/auth/callback?code=abc",
        ] {
            assert!(
                !check_studio_handoff(bad, "studio.kalem.ink"),
                "refused: {bad}"
            );
        }
    }

    #[test]
    fn published_site_pins_slug_or_server_custom_domain() {
        assert!(check_published_site(
            "https://my-novel.kalem.page/",
            "my-novel",
            None
        ));
        assert!(check_published_site(
            "https://my-novel.kalem.page/c/ch_1",
            "my-novel",
            Some("books.example.org")
        ));
        assert!(check_published_site(
            "https://books.example.org/c/ch_1",
            "my-novel",
            Some("books.example.org")
        ));
        for bad in [
            "http://my-novel.kalem.page/",
            "https://other-book.kalem.page/",
            "https://evil.example/",
            "https://books.example.org:8443/",
            "https://my-novel.kalem.page@evil.example/",
        ] {
            assert!(
                !check_published_site(bad, "my-novel", Some("books.example.org")),
                "refused: {bad}"
            );
        }
    }
}
