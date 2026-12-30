pub mod create;
pub mod fs_scan;
pub mod pull;
pub mod registry;
pub mod scan;
pub mod scan_timeline;

use rand::RngExt;
use unicode_normalization::UnicodeNormalization;

use crate::{Error, Result};

pub const MAX_SERIES_TITLE_CHARS: usize = 120;

pub fn is_valid_series_id(id: &str) -> bool {
    let Some(hex) = id.strip_prefix("ser_") else {
        return false;
    };
    hex.len() == 8 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

pub fn generate_series_id(taken: impl Fn(&str) -> bool) -> String {
    let mut rng = rand::rng();
    loop {
        let v: u32 = rng.random();
        let cand = format!("ser_{v:08x}");
        if !taken(&cand) {
            return cand;
        }
    }
}

pub fn clean_series_title(raw: &str) -> Result<String> {
    if raw.contains(['\n', '\r']) {
        return Err(Error::Invalid("series title must be a single line".into()));
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(Error::Invalid("series title is empty".into()));
    }
    if trimmed.chars().count() > MAX_SERIES_TITLE_CHARS {
        return Err(Error::Invalid(format!(
            "series title exceeds {MAX_SERIES_TITLE_CHARS} characters"
        )));
    }
    Ok(trimmed.to_string())
}

pub fn clean_book_number(raw: Option<&str>) -> Result<Option<String>> {
    let Some(s) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    if !crate::export::ir::is_valid_series_number(s) {
        return Err(Error::Invalid(format!("invalid book number `{s}`")));
    }
    Ok(Some(s.to_string()))
}

pub fn fold_name(s: &str) -> String {
    let stripped: String = s.nfd().filter(|&c| c != '\u{0304}').nfc().collect();
    let mut out = String::with_capacity(stripped.len());
    let mut in_ws = false;
    for ch in stripped.trim().chars() {
        if ch.is_whitespace() {
            if !in_ws {
                out.push(' ');
                in_ws = true;
            }
        } else {
            for lc in ch.to_lowercase() {
                out.push(lc);
            }
            in_ws = false;
        }
    }
    out
}
