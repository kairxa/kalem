const URL_MAX: usize = 2048;

// adr:e4-2c-3-books-openers
#[must_use]
pub fn strict(url: &str) -> Option<&str> {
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
pub fn is_openable(url: &str) -> bool {
    url.strip_prefix("https://")
        .is_some_and(|rest| !rest.is_empty() && !rest.starts_with('/'))
        && !url.chars().any(|c| c.is_whitespace() || c.is_control())
}

pub fn launch_browser(url: &str) -> Result<(), String> {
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
        (crate::android::bridge()?.open_in_browser)(url)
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
