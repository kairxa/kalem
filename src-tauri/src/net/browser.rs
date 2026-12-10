const URL_MAX: usize = 2048;

// adr:e4-2c-3-books-openers
#[must_use]
pub(crate) fn strict(url: &str) -> Option<&str> {
    if url.len() > URL_MAX || !url.is_ascii() || !is_openable(url) {
        return None;
    }
    let rest = url.strip_prefix("https://")?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..end];
    if authority.is_empty() {
        return None;
    }
    if authority
        .bytes()
        .any(|b| b == b'@' || b == b':' || b == b'%' || b == b'\\')
    {
        return None;
    }
    if authority.bytes().any(|b| b.is_ascii_uppercase()) {
        return None;
    }
    if authority.ends_with('.') {
        return None;
    }
    Some(authority)
}

#[must_use]
pub(crate) fn is_openable(url: &str) -> bool {
    url.strip_prefix("https://")
        .is_some_and(|rest| !rest.is_empty() && !rest.starts_with('/'))
        && !url.chars().any(|c| c.is_whitespace() || c.is_control())
}

#[cfg(feature = "publish")]
#[must_use]
pub(crate) fn check_studio_handoff(url: &str, allowed_host: &str) -> bool {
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

#[cfg(feature = "publish")]
#[must_use]
pub(crate) fn check_published_site(url: &str, slug: &str, custom_domain: Option<&str>) -> bool {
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

#[cfg(all(feature = "publish", any(test, not(target_os = "android"))))]
#[must_use]
pub(crate) fn check_publish_connect(url: &str, allowed_host: &str) -> bool {
    let Some(authority) = strict(url) else {
        return false;
    };
    if authority != allowed_host || url.contains('#') {
        return false;
    }
    let expected_prefix = format!("https://{allowed_host}/publish/connect?");
    url.starts_with(&expected_prefix)
}

pub(crate) fn launch_browser(url: &str) -> Result<(), String> {
    if !is_openable(url) {
        return Err("only an https link opens in the browser".into());
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let (verb, file) = (wide("open"), wide(url));
        // SAFETY: both strings are NUL-terminated and live across the call.
        let h = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                file.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        if h as usize > 32 {
            Ok(())
        } else {
            Err("the browser didn't open".into())
        }
    }
    #[cfg(target_os = "android")]
    {
        crate::mobile::open_in_browser(url)
    }
    #[cfg(not(any(windows, target_os = "android")))]
    {
        let program = if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        std::process::Command::new(program)
            .arg(url)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map(|_| ())
            .map_err(|_| "the browser didn't open".into())
    }
}

#[cfg(all(test, feature = "publish"))]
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
