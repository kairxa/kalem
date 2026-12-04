use kalem_sync_engine::model::{Millis, WallMillis};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Link {
    Challenge,
    Portal,
    Checkout,
    Notice,
}

const KALEM_INK: &str = "kalem.ink";

const URL_MAX: usize = 2048;

#[must_use]
pub fn check(link: Link, url: &str, base: &str) -> bool {
    let Some(authority) = strict(url) else {
        return false;
    };
    match link {
        Link::Challenge => authority == base,
        Link::Portal => true,
        Link::Checkout => {
            authority == KALEM_INK
                && !url
                    .strip_prefix("https://")
                    .is_some_and(|rest| rest.contains('?') || rest.contains('#'))
        }
        Link::Notice => authority == KALEM_INK,
    }
}

#[must_use]
pub fn check_final(url: &str) -> bool {
    strict(url).is_some_and(|authority| authority == KALEM_INK) && fragment_ok(url)
}

// adr:e4-2c-3-books-openers
fn strict(url: &str) -> Option<&str> {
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

fn fragment_ok(url: &str) -> bool {
    let Some(hash) = url.find('#') else {
        return false;
    };
    let Some(rest) = url[hash + 1..].strip_prefix("account=") else {
        return false;
    };
    let Some((id, day)) = rest.split_once("&codeUntil=") else {
        return false;
    };
    if id.is_empty() || id.contains('&') {
        return false;
    }
    let day = day.as_bytes();
    day.len() == 10
        && day[4] == b'-'
        && day[7] == b'-'
        && day[0..4].iter().all(|b| b.is_ascii_digit())
        && day[5..7].iter().all(|b| b.is_ascii_digit())
        && day[8..10].iter().all(|b| b.is_ascii_digit())
}

#[must_use]
pub fn checkout_day(code_until: Option<Millis>, today: WallMillis) -> String {
    code_until
        .and_then(|until| day_of(until.as_u64()))
        .or_else(|| day_of(today.unix_ms()))
        .expect("the wall clock reads as a UTC day")
}

fn day_of(millis: u64) -> Option<String> {
    let millis = i64::try_from(millis).ok()?;
    chrono::DateTime::from_timestamp_millis(millis).map(|at| at.format("%Y-%m-%d").to_string())
}

pub fn open_in_browser(url: &str) -> Result<(), String> {
    #[cfg(kalem_staging)]
    if !check(
        Link::Challenge,
        url,
        super::http::STAGING_BASE_URL.trim_start_matches("https://"),
    ) {
        return Err("the link is outside the Sync host".into());
    }
    if !is_openable(url) {
        return Err("only an https link opens in the browser".into());
    }
    launch_browser(url)
}

fn legal_url(document: &str, indonesian: bool) -> Option<&'static str> {
    match (document, indonesian) {
        ("terms", false) => Some("https://kalem.ink/terms"),
        ("privacy", false) => Some("https://kalem.ink/privacy"),
        ("terms", true) => Some("https://kalem.ink/id/terms"),
        ("privacy", true) => Some("https://kalem.ink/id/privacy"),
        ("download", _) => Some("https://kalem.ink"),
        _ => None,
    }
}

pub(crate) fn open_legal(document: &str, indonesian: bool) -> bool {
    legal_url(document, indonesian).is_some_and(|url| launch_browser(url).is_ok())
}

fn launch_browser(url: &str) -> Result<(), String> {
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

fn is_openable(url: &str) -> bool {
    url.strip_prefix("https://")
        .is_some_and(|rest| !rest.is_empty() && !rest.starts_with('/'))
        && !url.chars().any(|c| c.is_whitespace() || c.is_control())
}

#[cfg(test)]
mod tests {
    use super::{Link, check, check_final, checkout_day, is_openable, legal_url};

    #[test]
    fn legal_pages_are_fixed_for_each_language() {
        assert_eq!(legal_url("terms", false), Some("https://kalem.ink/terms"));
        assert_eq!(
            legal_url("privacy", false),
            Some("https://kalem.ink/privacy")
        );
        assert_eq!(legal_url("terms", true), Some("https://kalem.ink/id/terms"));
        assert_eq!(
            legal_url("privacy", true),
            Some("https://kalem.ink/id/privacy")
        );
        assert_eq!(legal_url("download", false), Some("https://kalem.ink"));
        assert_eq!(legal_url("download", true), Some("https://kalem.ink"));
        assert_eq!(legal_url("https://example.org", false), None);
    }

    #[test]
    fn only_https_links_reach_the_system_opener() {
        assert!(is_openable("https://sync.kalem.ink/challenge#abc"));
        assert!(is_openable(
            "https://kalem.ink/sync/checkout#account=x&codeUntil=2026-12-01"
        ));
        for bad in [
            "http://sync.kalem.ink/",
            "file:///C:/Windows/System32/calc.exe",
            "C:\\Windows\\System32\\calc.exe",
            "javascript:alert(1)",
            "-https://x",
            "https://",
            "https:///etc/passwd",
            "https://a b",
            "https://a\nb",
            "",
        ] {
            assert!(!is_openable(bad), "refused: {bad:?}");
        }
    }

    const BASE: &str = "sync.kalem.ink";

    #[test]
    fn a_challenge_opens_only_on_the_request_host() {
        for good in [
            "https://sync.kalem.ink/challenge#abc",
            "https://sync.kalem.ink",
            "https://sync.kalem.ink#abc",
            "https://sync.kalem.ink/challenge?id=abc",
        ] {
            assert!(check(Link::Challenge, good, BASE), "opens: {good:?}");
        }
        for bad in [
            "http://sync.kalem.ink/challenge#abc",
            "https://sync.kalem.ink.evil.example/challenge#abc",
            "https://evil.sync.kalem.ink/challenge#abc",
            "https://evil.example/sync.kalem.ink",
            "https://sync.kalem.ink@evil.example/",
            "https://sync.kalem.ink\\@evil.example/",
            "https://sync.kalem.ink%2f.evil.example/",
            "https://sync。kalem.ink/",
            "https://SYNC.kalem.ink/",
            "https://sync.kalem.ink:444/",
            "https://sync.kalem.ink./",
            "https://[::1]/challenge",
            "HTTPS://sync.kalem.ink/",
            "https:/sync.kalem.ink/",
            "//sync.kalem.ink/",
            "https://sync.kalem.ink/a b",
        ] {
            assert!(!check(Link::Challenge, bad, BASE), "refused: {bad:?}");
        }
        let long = format!("https://sync.kalem.ink/{}", "a".repeat(2048));
        assert!(!check(Link::Challenge, &long, BASE), "refused: overlong");
        assert!(!check(
            Link::Challenge,
            "https://sync.kalem.ink/challenge#abc",
            "staging.example"
        ));
    }

    #[test]
    fn the_checkout_checks_its_base_and_its_final_fragment() {
        assert!(check(
            Link::Checkout,
            "https://kalem.ink/sync/checkout",
            BASE
        ));
        assert!(check(Link::Checkout, "https://kalem.ink", BASE));
        for bad in [
            "https://kalem.ink/sync/checkout?x=1",
            "https://kalem.ink/sync/checkout#account=x&codeUntil=2026-12-01",
            "https://kalem.ink.evil.example/sync/checkout",
            "https://evil.kalem.ink/sync/checkout",
            "https://evil.example/kalem.ink",
            "https://kalem.ink@evil.example/",
            "http://kalem.ink/sync/checkout",
        ] {
            assert!(!check(Link::Checkout, bad, BASE), "refused: {bad:?}");
        }
        assert!(check_final(
            "https://kalem.ink/sync/checkout#account=qaaa&codeUntil=2026-12-01"
        ));
        for bad in [
            "https://kalem.ink/sync/checkout",
            "https://kalem.ink/sync/checkout#account=&codeUntil=2026-12-01",
            "https://kalem.ink/sync/checkout#account=qaaa&codeUntil=2026-12-1",
            "https://kalem.ink/sync/checkout#account=qaaa&codeUntil=2026-13-01x",
            "https://kalem.ink/sync/checkout#account=qa&aa&codeUntil=2026-12-01",
            "https://kalem.ink/sync/checkout#codeUntil=2026-12-01",
            "https://kalem.ink.evil.example/sync/checkout#account=qaaa&codeUntil=2026-12-01",
        ] {
            assert!(!check_final(bad), "refused: {bad:?}");
        }
    }

    #[test]
    fn a_notice_link_stays_on_kalem_ink() {
        assert!(check(Link::Notice, "https://kalem.ink/terms", BASE));
        assert!(check(
            Link::Notice,
            "https://kalem.ink/notices/price?lang=id#change",
            BASE
        ));
        for bad in [
            "https://kalem.ink.evil.example/",
            "https://evil.kalem.ink/terms",
            "https://evil.example/kalem.ink/terms",
            "https://kalem.ink@evil.example/terms",
            "http://kalem.ink/terms",
        ] {
            assert!(!check(Link::Notice, bad, BASE), "refused: {bad:?}");
        }
    }

    #[test]
    fn the_portal_checks_strictly_without_pinning_its_host() {
        for good in [
            "https://billing.provider.example/pay?session=abc",
            "https://sync.kalem.ink/portal",
        ] {
            assert!(check(Link::Portal, good, BASE), "opens: {good:?}");
        }
        for bad in [
            "https://billing.provider.example@evil.example/",
            "https://BILLING.provider.example/",
            "https://billing.provider.example:444/",
            "https://billing.provider.example./",
            "https://billing.provider.example%2f.evil.example/",
            "https://bіlling.provider.example/",
            "https://billing。provider.example/",
            "https://billing\\.provider.example/",
            "http://billing.provider.example/",
        ] {
            assert!(!check(Link::Portal, bad, BASE), "refused: {bad:?}");
        }
        let long = format!("https://billing.provider.example/{}", "a".repeat(2048));
        assert!(!check(Link::Portal, &long, BASE), "refused: overlong");
    }

    #[test]
    fn the_checkout_day_falls_back_to_today() {
        use kalem_sync_engine::model::{Millis, WallMillis};
        let code = Millis::from_u64(1_796_083_200_000);
        let today = WallMillis::from_unix_ms(1_799_107_200_000);
        assert_eq!(
            checkout_day(Some(code), today),
            "2026-12-01",
            "the code months' end"
        );
        assert_eq!(checkout_day(None, today), "2027-01-05", "today with none");
        assert_eq!(
            checkout_day(Some(Millis::from_u64(u64::MAX)), today),
            "2027-01-05",
            "today past the range"
        );
    }
}
