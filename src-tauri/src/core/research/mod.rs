pub mod clip;
pub mod net;
pub mod tls_pq;

use std::cmp::Ordering;

use unicode_normalization::UnicodeNormalization;

use crate::core::model::{ResearchKind, ResearchRefusal};
use crate::core::project::naming::{UNTITLED, stem_for_title};

pub const RESEARCH_DIR: &str = "research";
pub const NOTES_FOLDER_ID: &str = "research-folder";
pub const MAX_ADD: u64 = 100 * 1024 * 1024;
pub const MAX_IMPORT: usize = 50;
pub const MAX_ITEMS: usize = 5000;

pub fn is_research_path(path: &str) -> bool {
    path == RESEARCH_DIR || path.starts_with("research/")
}

pub fn ext_of(name: &str) -> String {
    match name.rfind('.') {
        Some(i) if i > 0 => name[i + 1..].to_lowercase(),
        _ => String::new(),
    }
}

pub fn stem_of(name: &str) -> &str {
    match name.rfind('.') {
        Some(i) if i > 0 => &name[..i],
        _ => name,
    }
}

pub fn is_note_ext(ext: &str) -> bool {
    matches!(ext, "md" | "markdown")
}

pub const OPENS: &[&str] = &[
    "doc", "docx", "odt", "rtf", "txt", "pages", "fdx", "fountain", "xls", "xlsx", "ods", "csv",
    "tsv", "numbers", "ppt", "pptx", "odp", "key", "epub", "mobi", "azw", "azw3", "fb2", "djvu",
    "heic", "heif", "tif", "tiff", "bmp", "avif", "psd", "mp3", "m4a", "wav", "flac", "ogg", "oga",
    "opus", "aac", "aif", "aiff", "mp4", "m4v", "mov", "webm", "mkv", "avi",
];

pub fn openable(name: &str) -> bool {
    let last = name.rsplit('/').next().unwrap_or(name);
    if last.ends_with(['.', ' ']) {
        return false;
    }
    let ext = last.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
    ext.is_ascii() && OPENS.contains(&ext.to_ascii_lowercase().as_str())
}

pub fn kind_of(name: &str) -> ResearchKind {
    match ext_of(name).as_str() {
        "md" | "markdown" => ResearchKind::Note,
        "pdf" => ResearchKind::Pdf,
        "png" | "jpg" | "jpeg" | "gif" | "webp" => ResearchKind::Image,
        _ => ResearchKind::Other,
    }
}

pub fn image_magic(b: &[u8]) -> Option<&'static str> {
    if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if b.starts_with(b"\xFF\xD8\xFF") {
        Some("jpg")
    } else if b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a") {
        Some("gif")
    } else if b.len() >= 12 && &b[..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        Some("webp")
    } else {
        None
    }
}

pub fn is_pdf(b: &[u8]) -> bool {
    b.starts_with(b"%PDF-")
}

const BOM: &[u8] = b"\xEF\xBB\xBF";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Checked {
    File { ext: String },
    Note { text: String },
}

pub fn check(name: &str, bytes: &[u8]) -> Result<Checked, ResearchRefusal> {
    if bytes.is_empty() {
        return Err(ResearchRefusal::Empty);
    }
    if bytes.len() as u64 > MAX_ADD {
        return Err(ResearchRefusal::TooLarge);
    }
    let ext = ext_of(name);
    match ext.as_str() {
        "pdf" if is_pdf(bytes) => Ok(Checked::File { ext }),
        "png" | "jpg" | "jpeg" | "gif" | "webp" if image_magic(bytes).is_some() => {
            Ok(Checked::File { ext })
        }
        "md" | "markdown" | "txt" => {
            let b = bytes.strip_prefix(BOM).unwrap_or(bytes);
            match std::str::from_utf8(b) {
                Ok(t) => Ok(Checked::Note {
                    text: t.to_string(),
                }),
                Err(_) => Err(ResearchRefusal::Unreadable),
            }
        }
        "pdf" | "png" | "jpg" | "jpeg" | "gif" | "webp" => Err(ResearchRefusal::Unreadable),
        _ => Err(ResearchRefusal::Unsupported),
    }
}

pub fn file_stem(source_stem: &str) -> String {
    let stem = stem_for_title(source_stem);
    if stem == UNTITLED && !source_stem.trim().eq_ignore_ascii_case(UNTITLED) {
        "file".to_string()
    } else {
        stem
    }
}

pub fn kept_ext(source_name: &str) -> String {
    match ext_of(source_name).as_str() {
        "txt" => "md".into(),
        e => e.to_string(),
    }
}

pub fn valid_path(path: &str) -> bool {
    !path.contains(['\\', '\0'])
        && !path.starts_with('/')
        && !path.contains(':')
        && path.starts_with("research/")
        && path
            .split('/')
            .all(|s| !s.is_empty() && s != "." && s != "..")
}

pub fn fold(s: &str) -> Vec<char> {
    s.nfkd()
        .filter(|c| !unicode_normalization::char::is_combining_mark(*c))
        .flat_map(char::to_lowercase)
        .collect()
}

pub fn natural(a: &[char], b: &[char]) -> Ordering {
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i].is_ascii_digit() && b[j].is_ascii_digit() {
            let run = |s: &[char], mut k: usize| {
                let start = k;
                while k < s.len() && s[k].is_ascii_digit() {
                    k += 1;
                }
                (start, k)
            };
            let ((s1, e1), (s2, e2)) = (run(a, i), run(b, j));
            let trim = |s: &[char], st: usize, e: usize| {
                let mut st = st;
                while st + 1 < e && s[st] == '0' {
                    st += 1;
                }
                s[st..e].to_vec()
            };
            let (n1, n2) = (trim(a, s1, e1), trim(b, s2, e2));
            let o = n1.len().cmp(&n2.len()).then_with(|| n1.cmp(&n2));
            if o != Ordering::Equal {
                return o;
            }
            i = e1;
            j = e2;
        } else {
            match a[i].cmp(&b[j]) {
                Ordering::Equal => {
                    i += 1;
                    j += 1;
                }
                o => return o,
            }
        }
    }
    (a.len() - i).cmp(&(b.len() - j))
}

pub fn compare(a_title: &str, a_path: &str, b_title: &str, b_path: &str) -> Ordering {
    natural(&fold(a_title), &fold(b_title)).then_with(|| a_path.cmp(b_path))
}

pub fn yaml_scalar(value: &str) -> String {
    let plain_ok = !value.is_empty()
        && value.trim() == value
        && !value.contains(['\n', '\r', '\t'])
        && crate::core::project::format::from_yaml::<serde_json::Value>(
            format!("k: {value}\n").as_bytes(),
        )
        .ok()
        .and_then(|v| v.get("k").and_then(|k| k.as_str().map(str::to_string)))
        .as_deref()
            == Some(value);
    if plain_ok {
        value.to_string()
    } else {
        serde_json::to_string(value).expect("a string serialises")
    }
}

pub fn front_block(keys: &[(&str, Option<&str>)]) -> String {
    let mut out = String::from("---\n");
    for (k, v) in keys {
        if let Some(v) = v {
            out.push_str(&format!("{k}: {}\n", yaml_scalar(v)));
        }
    }
    out.push_str("---\n");
    out
}

pub fn clip_body(text: &str) -> String {
    let mut t = text.replace("\r\n", "\n").replace('\r', "\n");
    while t.ends_with('\n') {
        t.pop();
    }
    t.push('\n');
    t
}

pub fn one_line(s: &str, max: usize) -> String {
    let joined = s.split_whitespace().collect::<Vec<_>>().join(" ");
    joined
        .chars()
        .take(max)
        .collect::<String>()
        .trim()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scalars_round_trip() {
        for v in [
            "Plain title",
            "Tōrō nagashi: floating lanterns",
            "https://example.org/a?b=c#d",
            "2026-10-20T19:04:00+07:00",
            "true",
            "123",
            "- dash",
            "# hash",
            "a: b",
            "quote \"x\"",
            " lead",
            "[x]",
            "null",
            "~",
            "",
        ] {
            let line = format!("k: {}\n", yaml_scalar(v));
            let back: serde_json::Value =
                crate::core::project::format::from_yaml(line.as_bytes()).unwrap();
            assert_eq!(back["k"].as_str(), Some(v), "{line}");
        }
        assert_eq!(
            yaml_scalar("https://example.org/x"),
            "https://example.org/x"
        );
        assert_eq!(
            yaml_scalar("2026-10-20T19:04:00+07:00"),
            "2026-10-20T19:04:00+07:00"
        );
    }

    #[test]
    fn paths() {
        assert!(valid_path("research/a.pdf"));
        assert!(valid_path("research/sub/a.pdf"));
        for bad in [
            "../x.pdf",
            "manuscript/a.md",
            "research/../kalem.yaml",
            "/research/a.pdf",
            "research\\a.pdf",
            "C:/research/a.pdf",
            "research",
            "research//a.pdf",
            "research/./a.pdf",
        ] {
            assert!(!valid_path(bad), "{bad}");
        }
    }

    #[test]
    fn clip_bodies() {
        assert_eq!(
            clip_body("Line one\r\n\r\nLine two"),
            "Line one\n\nLine two\n"
        );
        assert_eq!(clip_body("x\n\n\n"), "x\n");
    }
}
