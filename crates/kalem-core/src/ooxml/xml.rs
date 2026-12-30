use roxmltree::{Document, ParsingOptions};

use crate::{Error, Result};

use super::fmt_err;

pub const MAX_XML_LT: usize = 250_000;
pub const MAX_XML_EQ: usize = 500_000;
pub const MAX_XML_DEPTH: usize = 128;
pub const MAX_ATTRS_PER_TAG: usize = 64;
pub const MAX_ATTR_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_XMLNS_DECLS: usize = 256;
pub const MAX_XML_NODES: u32 = 500_000;

pub fn parse_xml<'a>(bytes: &'a [u8], part: &str) -> Result<Document<'a>> {
    let text = std::str::from_utf8(bytes).map_err(|_| fmt_err(part, "invalid UTF-8 XML"))?;
    scan_xml_budget(text.as_bytes(), part)?;
    Document::parse_with_options(
        text,
        ParsingOptions {
            allow_dtd: false,
            nodes_limit: MAX_XML_NODES,
            ..Default::default()
        },
    )
    .map_err(|e| fmt_err(part, format!("malformed XML: {e}")))
}

pub fn scan_xml_budget(bytes: &[u8], part: &str) -> Result<()> {
    let mut raw_lt = 0usize;
    let mut raw_eq = 0usize;
    for &b in bytes {
        if b == b'<' {
            raw_lt += 1;
            if raw_lt > MAX_XML_LT {
                return Err(Error::Invalid(format!("{part}: XML exceeds tag budget")));
            }
        } else if b == b'=' {
            raw_eq += 1;
            if raw_eq > MAX_XML_EQ {
                return Err(Error::Invalid(format!(
                    "{part}: XML exceeds attribute budget"
                )));
            }
        }
    }

    let mut lt_count = 0usize;
    let mut eq_count = 0usize;
    let mut depth = 0usize;
    let mut attr_bytes = 0usize;
    let mut xmlns_count = 0usize;

    let mut i = 0usize;
    let len = bytes.len();
    while i < len {
        let b = bytes[i];
        if b == b'=' {
            eq_count += 1;
            if eq_count > MAX_XML_EQ {
                return Err(Error::Invalid(format!(
                    "{part}: XML exceeds attribute budget"
                )));
            }
            i += 1;
            continue;
        }
        if b != b'<' {
            i += 1;
            continue;
        }
        lt_count += 1;
        if lt_count > MAX_XML_LT {
            return Err(Error::Invalid(format!("{part}: XML exceeds tag budget")));
        }
        if bytes[i..].starts_with(b"<!--") {
            let Some(end) = find_bytes(&bytes[i + 4..], b"-->") else {
                return Err(fmt_err(part, "unclosed XML comment"));
            };
            eq_count += count_byte(&bytes[i + 4..i + 4 + end], b'=');
            if eq_count > MAX_XML_EQ {
                return Err(Error::Invalid(format!(
                    "{part}: XML exceeds attribute budget"
                )));
            }
            i = i + 4 + end + 3;
            continue;
        }
        if bytes[i..].starts_with(b"<![CDATA[") {
            let Some(end) = find_bytes(&bytes[i + 9..], b"]]>") else {
                return Err(fmt_err(part, "unclosed CDATA section"));
            };
            eq_count += count_byte(&bytes[i + 9..i + 9 + end], b'=');
            if eq_count > MAX_XML_EQ {
                return Err(Error::Invalid(format!(
                    "{part}: XML exceeds attribute budget"
                )));
            }
            i = i + 9 + end + 3;
            continue;
        }
        if bytes[i..].starts_with(b"<?") {
            let Some(end) = find_bytes(&bytes[i + 2..], b"?>") else {
                return Err(fmt_err(part, "unclosed XML processing instruction"));
            };
            eq_count += count_byte(&bytes[i + 2..i + 2 + end], b'=');
            if eq_count > MAX_XML_EQ {
                return Err(Error::Invalid(format!(
                    "{part}: XML exceeds attribute budget"
                )));
            }
            i = i + 2 + end + 2;
            continue;
        }
        if i + 1 < len && bytes[i + 1] == b'!' {
            if starts_with_ascii_ci(&bytes[i..], b"<!doctype")
                || starts_with_ascii_ci(&bytes[i..], b"<!entity")
            {
                return Err(Error::Invalid(format!(
                    "{part}: DOCTYPE and ENTITY declarations are not allowed"
                )));
            }
            return Err(Error::Invalid(format!(
                "{part}: unsupported XML declaration"
            )));
        }
        if i + 1 < len && bytes[i + 1] == b'/' {
            depth = depth.saturating_sub(1);
            let Some(rel_end) = bytes[i + 2..].iter().position(|&c| c == b'>') else {
                return Err(fmt_err(part, "unclosed end tag"));
            };
            i = i + 2 + rel_end + 1;
            continue;
        }

        let mut j = i + 1;
        while j < len && !bytes[j].is_ascii_whitespace() && bytes[j] != b'>' && bytes[j] != b'/' {
            j += 1;
        }
        let mut tag_attrs = 0usize;
        let mut self_closing = false;
        while j < len {
            while j < len && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j >= len {
                return Err(fmt_err(part, "unclosed start tag"));
            }
            if bytes[j] == b'>' {
                j += 1;
                break;
            }
            if bytes[j] == b'/' && j + 1 < len && bytes[j + 1] == b'>' {
                self_closing = true;
                j += 2;
                break;
            }
            let name_start = j;
            while j < len && !bytes[j].is_ascii_whitespace() && bytes[j] != b'=' && bytes[j] != b'>'
            {
                j += 1;
            }
            let attr_name = &bytes[name_start..j];
            if attr_name == b"xmlns" || attr_name.starts_with(b"xmlns:") {
                xmlns_count += 1;
                if xmlns_count > MAX_XMLNS_DECLS {
                    return Err(Error::Invalid(format!(
                        "{part}: XML exceeds namespace declaration limit"
                    )));
                }
            }
            while j < len && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j >= len || bytes[j] != b'=' {
                return Err(fmt_err(part, "malformed XML attribute"));
            }
            eq_count += 1;
            if eq_count > MAX_XML_EQ {
                return Err(Error::Invalid(format!(
                    "{part}: XML exceeds attribute budget"
                )));
            }
            j += 1;
            while j < len && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j >= len || (bytes[j] != b'"' && bytes[j] != b'\'') {
                return Err(fmt_err(part, "unquoted XML attribute"));
            }
            let quote = bytes[j];
            j += 1;
            let val_start = j;
            while j < len && bytes[j] != quote {
                if bytes[j] == b'=' {
                    eq_count += 1;
                    if eq_count > MAX_XML_EQ {
                        return Err(Error::Invalid(format!(
                            "{part}: XML exceeds attribute budget"
                        )));
                    }
                }
                j += 1;
            }
            if j >= len {
                return Err(fmt_err(part, "unclosed attribute value"));
            }
            let val_len = j - val_start;
            j += 1;
            tag_attrs += 1;
            if tag_attrs > MAX_ATTRS_PER_TAG {
                return Err(Error::Invalid(format!(
                    "{part}: XML element has too many attributes"
                )));
            }
            attr_bytes = attr_bytes.saturating_add(attr_name.len() + val_len);
            if attr_bytes > MAX_ATTR_BYTES {
                return Err(Error::Invalid(format!(
                    "{part}: XML exceeds total attribute byte limit"
                )));
            }
        }
        if !self_closing {
            depth += 1;
            if depth > MAX_XML_DEPTH {
                return Err(Error::Invalid(format!(
                    "{part}: XML exceeds maximum nesting depth"
                )));
            }
        }
        i = j;
    }
    Ok(())
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn count_byte(bytes: &[u8], needle: u8) -> usize {
    bytes.iter().filter(|&&b| b == needle).count()
}

fn starts_with_ascii_ci(bytes: &[u8], prefix: &[u8]) -> bool {
    bytes.len() >= prefix.len()
        && bytes[..prefix.len()]
            .iter()
            .zip(prefix)
            .all(|(a, b)| a.to_ascii_lowercase() == *b)
}
