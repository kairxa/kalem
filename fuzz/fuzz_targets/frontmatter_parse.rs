#![no_main]

use kalem_core::project::frontmatter;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if data.len() > 128 * 1024 {
        return;
    }
    let split = frontmatter::split(data);
    let _ = frontmatter::has_id_key(split.yaml);
    let _ = frontmatter::insert_id(data, "abcd1234");
    if let Ok((parsed, _front)) = frontmatter::parse(data) {
        let _ = frontmatter::has_id_key(parsed.yaml);
    }
});
