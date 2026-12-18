pub mod errors;
pub mod html_check;
pub mod patch;
pub mod quote_extract;
pub mod slug;
pub mod wire;

use sha2::{Digest, Sha256};

pub static KALEM_PUBLISH_CLIENT_MARKER: &[u8] = b"KALEM_PUBLISH_CLIENT_V1";
pub const CONTRACT_VERSION: &str = "0.19";
pub const MAX_HTML_FRAGMENT_BYTES: usize = 512 * 1024;
pub const MAX_HTML_DEPTH: usize = 32;
pub const MAX_HTML_NODES: usize = 10_000;
pub const MAX_SNAPSHOT_RESPONSE_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_QUOTE_SOURCE_RESPONSE_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_QUOTE_LINKS_LIST_RESPONSE_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_JSON_RESPONSE_BYTES: usize = 65_536;

#[must_use]
pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}
