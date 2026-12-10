use std::collections::{BTreeMap, BTreeSet};

use crate::slug::{is_valid_strict_https_url, validate_node_id, validate_sha256_hex};
use crate::{MAX_HTML_DEPTH, MAX_HTML_FRAGMENT_BYTES, MAX_HTML_NODES};

pub const EXTERNAL_REL: &str = "nofollow ugc noopener";

pub const ALLOWED_TAGS: &[&str] = &[
    "p",
    "br",
    "hr",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "blockquote",
    "em",
    "strong",
    "i",
    "b",
    "u",
    "s",
    "del",
    "ins",
    "sup",
    "sub",
    "small",
    "code",
    "pre",
    "ul",
    "ol",
    "li",
    "dl",
    "dt",
    "dd",
    "figure",
    "figcaption",
    "img",
    "a",
    "section",
    "aside",
    "span",
    "div",
    "table",
    "thead",
    "tbody",
    "tr",
    "th",
    "td",
    "ruby",
    "rt",
    "rp",
];

const VOID_TAGS: &[&str] = &["br", "hr", "img"];

const ALLOWED_ATTR_NAMES: &[&str] = &[
    "id", "class", "lang", "dir", "href", "rel", "src", "alt", "width", "height", "loading",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HtmlCheckOk {
    pub has_images: bool,
    pub asset_hashes: Vec<String>,
    pub node_count: usize,
    pub max_depth: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HtmlCheckError {
    TooLarge { bytes: usize, max: usize },
    DisallowedHtml(String),
}

impl std::fmt::Display for HtmlCheckError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooLarge { bytes, max } => {
                write!(f, "HTML fragment {bytes} bytes exceeds max {max}")
            }
            Self::DisallowedHtml(reason) => f.write_str(reason),
        }
    }
}

impl std::error::Error for HtmlCheckError {}

pub fn validate_canonical_html(input: &[u8]) -> Result<HtmlCheckOk, HtmlCheckError> {
    if input.len() > MAX_HTML_FRAGMENT_BYTES {
        return Err(HtmlCheckError::TooLarge {
            bytes: input.len(),
            max: MAX_HTML_FRAGMENT_BYTES,
        });
    }
    let html = std::str::from_utf8(input)
        .map_err(|_| HtmlCheckError::DisallowedHtml("invalid UTF-8 byte sequence".to_string()))?;
    if html.starts_with('\u{FEFF}') {
        return Err(HtmlCheckError::DisallowedHtml(
            "leading UTF-8 BOM is disallowed".to_string(),
        ));
    }
    if html.contains('\r') {
        return Err(HtmlCheckError::DisallowedHtml(
            "non-canonical CR line ending in HTML".to_string(),
        ));
    }

    let bytes = html.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut open_stack: Vec<&str> = Vec::new();
    let mut node_count = 0usize;
    let mut max_depth = 0usize;
    let mut has_images = false;
    let mut asset_hashes = BTreeSet::new();

    while i < len {
        let Some(rel_lt) = html[i..].find('<') else {
            if !html[i..].is_empty() {
                check_text_node(&html[i..])?;
                node_count += 1;
                if node_count > MAX_HTML_NODES {
                    return Err(HtmlCheckError::DisallowedHtml(format!(
                        "HTML node count exceeds max {MAX_HTML_NODES}"
                    )));
                }
            }
            break;
        };
        let lt = i + rel_lt;
        if lt > i {
            check_text_node(&html[i..lt])?;
            node_count += 1;
            if node_count > MAX_HTML_NODES {
                return Err(HtmlCheckError::DisallowedHtml(format!(
                    "HTML node count exceeds max {MAX_HTML_NODES}"
                )));
            }
        }
        if lt + 1 >= len {
            return Err(HtmlCheckError::DisallowedHtml(
                "truncated tag opening".to_string(),
            ));
        }
        let next = bytes[lt + 1];
        if next == b'!' || next == b'?' {
            return Err(HtmlCheckError::DisallowedHtml(
                "disallowed HTML comment or declaration".to_string(),
            ));
        }
        if next == b'/' {
            let Some(rel_gt) = html[lt + 2..].find('>') else {
                return Err(HtmlCheckError::DisallowedHtml(
                    "unterminated closing tag".to_string(),
                ));
            };
            let gt = lt + 2 + rel_gt;
            let close_name = &html[lt + 2..gt];
            if open_stack.pop() != Some(close_name) {
                return Err(HtmlCheckError::DisallowedHtml(
                    "mismatched or unbalanced closing tag".to_string(),
                ));
            }
            i = gt + 1;
            continue;
        }

        if !next.is_ascii_lowercase() {
            return Err(HtmlCheckError::DisallowedHtml(
                "unescaped \"<\" or non-canonical tag name in HTML".to_string(),
            ));
        }
        let mut name_end = lt + 2;
        while name_end < len
            && (bytes[name_end].is_ascii_lowercase() || bytes[name_end].is_ascii_digit())
        {
            name_end += 1;
        }
        let tag_name = &html[lt + 1..name_end];
        if !ALLOWED_TAGS.contains(&tag_name) {
            return Err(HtmlCheckError::DisallowedHtml(format!(
                "disallowed tag <{tag_name}>"
            )));
        }

        node_count += 1;
        if node_count > MAX_HTML_NODES {
            return Err(HtmlCheckError::DisallowedHtml(format!(
                "HTML node count exceeds max {MAX_HTML_NODES}"
            )));
        }

        let depth = open_stack.len() + 1;
        if depth > MAX_HTML_DEPTH {
            return Err(HtmlCheckError::DisallowedHtml(format!(
                "HTML nesting depth exceeds max {MAX_HTML_DEPTH}"
            )));
        }
        if depth > max_depth {
            max_depth = depth;
        }

        let (attrs, gt_pos) = scan_canonical_attrs(html, tag_name, name_end)?;
        validate_element_attrs(tag_name, &attrs, &mut asset_hashes)?;

        if tag_name == "img" {
            has_images = true;
        }
        if !VOID_TAGS.contains(&tag_name) {
            open_stack.push(tag_name);
        }
        i = gt_pos + 1;
    }

    if !open_stack.is_empty() {
        return Err(HtmlCheckError::DisallowedHtml(
            "unclosed tags in canonical HTML".to_string(),
        ));
    }

    Ok(HtmlCheckOk {
        has_images,
        asset_hashes: asset_hashes.into_iter().collect(),
        node_count,
        max_depth,
    })
}

fn check_text_node(text: &str) -> Result<(), HtmlCheckError> {
    if text.contains('>') {
        return Err(HtmlCheckError::DisallowedHtml(
            "unescaped \">\" in text node".to_string(),
        ));
    }
    Ok(())
}

fn scan_canonical_attrs<'a>(
    html: &'a str,
    tag_name: &str,
    start_cursor: usize,
) -> Result<(BTreeMap<&'a str, String>, usize), HtmlCheckError> {
    let bytes = html.as_bytes();
    let len = bytes.len();
    let mut cursor = start_cursor;
    let mut attrs = BTreeMap::new();

    loop {
        if cursor >= len {
            return Err(HtmlCheckError::DisallowedHtml(format!(
                "unterminated tag <{tag_name}>"
            )));
        }
        let c = bytes[cursor];
        if c == b'>' {
            return Ok((attrs, cursor));
        }
        if c != b' ' {
            return Err(HtmlCheckError::DisallowedHtml(format!(
                "non-canonical tag syntax on <{tag_name}>"
            )));
        }
        cursor += 1;
        let attr_start = cursor;
        while cursor < len && (bytes[cursor].is_ascii_lowercase() || bytes[cursor] == b'-') {
            cursor += 1;
        }
        if cursor == attr_start
            || cursor + 1 >= len
            || bytes[cursor] != b'='
            || bytes[cursor + 1] != b'"'
        {
            return Err(HtmlCheckError::DisallowedHtml(format!(
                "non-canonical attribute syntax on <{tag_name}>"
            )));
        }
        let attr_name = &html[attr_start..cursor];
        if !ALLOWED_ATTR_NAMES.contains(&attr_name) {
            return Err(HtmlCheckError::DisallowedHtml(format!(
                "disallowed attribute \"{attr_name}\" on <{tag_name}>"
            )));
        }
        if attrs.contains_key(attr_name) {
            return Err(HtmlCheckError::DisallowedHtml(format!(
                "duplicate attribute \"{attr_name}\" on <{tag_name}>"
            )));
        }
        let val_start = cursor + 2;
        let Some(rel_close) = html[val_start..].find('"') else {
            return Err(HtmlCheckError::DisallowedHtml(format!(
                "unterminated attribute value \"{attr_name}\" on <{tag_name}>"
            )));
        };
        let close_quote = val_start + rel_close;
        let decoded = decode_canonical_attr(&html[val_start..close_quote]);
        attrs.insert(attr_name, decoded);
        cursor = close_quote + 1;
    }
}

fn decode_canonical_attr(raw: &str) -> String {
    if !raw.contains('&') {
        return raw.to_string();
    }
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let tail = &rest[amp..];
        if let Some(after) = tail.strip_prefix("&amp;") {
            out.push('&');
            rest = after;
        } else if let Some(after) = tail.strip_prefix("&quot;") {
            out.push('"');
            rest = after;
        } else if let Some(after) = tail.strip_prefix("&nbsp;") {
            out.push('\u{00A0}');
            rest = after;
        } else if let Some(after) = tail.strip_prefix("&lt;") {
            out.push('<');
            rest = after;
        } else if let Some(after) = tail.strip_prefix("&gt;") {
            out.push('>');
            rest = after;
        } else {
            out.push('&');
            rest = &tail[1..];
        }
    }
    out.push_str(rest);
    out
}

fn validate_element_attrs(
    tag_name: &str,
    attrs: &BTreeMap<&str, String>,
    asset_hashes: &mut BTreeSet<String>,
) -> Result<(), HtmlCheckError> {
    for (&name, value) in attrs {
        match name {
            "id" => {
                if !is_valid_id(value) {
                    return Err(HtmlCheckError::DisallowedHtml(format!(
                        "invalid id \"{value}\" on <{tag_name}>"
                    )));
                }
            }
            "class" => {
                if !is_valid_class_attr(value) {
                    return Err(HtmlCheckError::DisallowedHtml(format!(
                        "disallowed class \"{value}\" on <{tag_name}>"
                    )));
                }
            }
            "lang" => {
                if !is_valid_lang_attr(value) {
                    return Err(HtmlCheckError::DisallowedHtml(format!(
                        "invalid lang \"{value}\" on <{tag_name}>"
                    )));
                }
            }
            "dir" => {
                if !matches!(value.as_str(), "ltr" | "rtl" | "auto") {
                    return Err(HtmlCheckError::DisallowedHtml(format!(
                        "invalid dir \"{value}\" on <{tag_name}>"
                    )));
                }
            }
            "href" if tag_name == "a" => {
                if !is_valid_href(value) {
                    return Err(HtmlCheckError::DisallowedHtml(format!(
                        "disallowed href \"{value}\" on <a>"
                    )));
                }
            }
            "rel" if tag_name == "a" => {
                if value != EXTERNAL_REL {
                    return Err(HtmlCheckError::DisallowedHtml(format!(
                        "rel on <a> must be exact \"{EXTERNAL_REL}\""
                    )));
                }
            }
            "src" if tag_name == "img" => {
                let Some(hash) = value.strip_prefix("/_assets/") else {
                    return Err(HtmlCheckError::DisallowedHtml(format!(
                        "disallowed img src \"{value}\""
                    )));
                };
                if !validate_sha256_hex(hash) {
                    return Err(HtmlCheckError::DisallowedHtml(format!(
                        "disallowed img src \"{value}\""
                    )));
                }
                asset_hashes.insert(hash.to_string());
            }
            "alt" if tag_name == "img" => {
                let utf16_len: usize = value.chars().map(char::len_utf16).sum();
                if utf16_len > 500 {
                    return Err(HtmlCheckError::DisallowedHtml(
                        "img alt exceeds 500 chars".to_string(),
                    ));
                }
            }
            "width" | "height" if tag_name == "img" => {
                if !is_valid_positive_dim(value) {
                    return Err(HtmlCheckError::DisallowedHtml(format!(
                        "invalid img {name} \"{value}\""
                    )));
                }
            }
            "loading" if tag_name == "img" => {
                if value != "lazy" {
                    return Err(HtmlCheckError::DisallowedHtml(
                        "img loading must be \"lazy\"".to_string(),
                    ));
                }
            }
            _ => {
                return Err(HtmlCheckError::DisallowedHtml(format!(
                    "disallowed attribute \"{name}\" on <{tag_name}>"
                )));
            }
        }
    }

    if tag_name == "a"
        && let Some(href) = attrs.get("href")
        && is_valid_strict_https_url(href)
        && attrs.get("rel").map(String::as_str) != Some(EXTERNAL_REL)
    {
        return Err(HtmlCheckError::DisallowedHtml(format!(
            "external https <a> missing mandatory rel=\"{EXTERNAL_REL}\""
        )));
    }
    if tag_name == "img" {
        if !attrs.contains_key("src") {
            return Err(HtmlCheckError::DisallowedHtml(
                "<img> missing required src".to_string(),
            ));
        }
        if !attrs.contains_key("alt") {
            return Err(HtmlCheckError::DisallowedHtml(
                "<img> missing required alt".to_string(),
            ));
        }
    }
    Ok(())
}

#[must_use]
pub fn is_valid_id(value: &str) -> bool {
    let suffix = value
        .strip_prefix("k-fn-")
        .or_else(|| value.strip_prefix("fn-"))
        .or_else(|| value.strip_prefix("k-h-"));
    let Some(s) = suffix else {
        return false;
    };
    !s.is_empty()
        && s.len() <= 60
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

fn is_valid_class_attr(value: &str) -> bool {
    if value.is_empty() || value.starts_with(' ') || value.ends_with(' ') || value.contains("  ") {
        return false;
    }
    value.split(' ').all(|tok| {
        let Some(rest) = tok.strip_prefix("kp-") else {
            return false;
        };
        !rest.is_empty()
            && rest.len() <= 40
            && rest
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    })
}

fn is_valid_lang_attr(value: &str) -> bool {
    let mut parts = value.split('-');
    let Some(primary) = parts.next() else {
        return false;
    };
    if primary.len() < 2 || primary.len() > 3 || !primary.bytes().all(|b| b.is_ascii_lowercase()) {
        return false;
    }
    parts.all(|sub| {
        sub.len() >= 2 && sub.len() <= 8 && sub.bytes().all(|b| b.is_ascii_alphanumeric())
    })
}

#[must_use]
pub fn is_valid_mailto_href(value: &str) -> bool {
    if value.len() > 254 {
        return false;
    }
    let Some(rest) = value.strip_prefix("mailto:") else {
        return false;
    };
    let Some((local, domain)) = rest.split_once('@') else {
        return false;
    };
    if local.is_empty() || local.len() > 64 {
        return false;
    }
    let local_ok = local.bytes().all(|b| {
        b.is_ascii_alphanumeric()
            || matches!(
                b,
                b'.' | b'!'
                    | b'#'
                    | b'$'
                    | b'%'
                    | b'&'
                    | b'\''
                    | b'*'
                    | b'+'
                    | b'/'
                    | b'='
                    | b'^'
                    | b'_'
                    | b'`'
                    | b'{'
                    | b'|'
                    | b'}'
                    | b'~'
                    | b'-'
            )
    });
    if !local_ok {
        return false;
    }
    let labels: Vec<&str> = domain.split('.').collect();
    if labels.len() < 2 {
        return false;
    }
    labels
        .iter()
        .all(|lbl| !lbl.is_empty() && lbl.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
}

fn is_valid_href(value: &str) -> bool {
    if let Some(frag) = value.strip_prefix('#') {
        return is_valid_id(frag);
    }
    if let Some(id) = value.strip_prefix("/c/") {
        return validate_node_id(id);
    }
    is_valid_mailto_href(value) || is_valid_strict_https_url(value)
}

fn is_valid_positive_dim(value: &str) -> bool {
    let b = value.as_bytes();
    if b.is_empty() || b.len() > 4 || b[0] == b'0' || !b.iter().all(u8::is_ascii_digit) {
        return false;
    }
    value.parse::<u32>().is_ok_and(|n| (1..=8192).contains(&n))
}
