#![no_main]

use kalem_core::research::clip::extract;
use kalem_core::research::net::parse_url;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if data.len() > 128 * 1024 {
        return;
    }
    let Ok(html) = std::str::from_utf8(data) else {
        return;
    };
    let url = parse_url("https://example.org/article").expect("valid static url");
    let _ = extract(html.to_string(), &url);
});
