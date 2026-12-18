use unicode_normalization::UnicodeNormalization;

use crate::sha256_hex;

pub const CANONICAL_QUOTE_EXTRACT_V: u32 = 1;
pub const MAX_QUOTE_LINK_CHARS: usize = 600;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanonicalQuoteSpan {
    pub start_utf16: u32,
    pub length_utf16: u32,
    pub quote_text: String,
    pub quote_sha256: String,
}

fn is_invisible_control(c: char) -> bool {
    let cp = c as u32;
    matches!(
        cp,
        0x0000..=0x001F
            | 0x007F..=0x009F
            | 0x00AD
            | 0x061C
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x2069
            | 0xFEFF
    )
}

fn collapse_whitespace(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_ws = false;
    for ch in input.chars() {
        if ch.is_whitespace() {
            if !in_ws {
                out.push(' ');
                in_ws = true;
            }
        } else {
            out.push(ch);
            in_ws = false;
        }
    }
    out
}

#[must_use]
pub fn sanitize_quote_text(raw: &str) -> String {
    let nfc: String = raw.nfc().collect();
    let collapsed = collapse_whitespace(&nfc);
    let stripped: String = collapsed
        .chars()
        .filter(|&c| !is_invisible_control(c))
        .collect();
    collapse_whitespace(&stripped).trim().to_string()
}

fn is_punct_trim_target(c: char) -> bool {
    matches!(c, ',' | '.' | ';' | ':' | '!' | '?')
}

#[must_use]
pub fn normalize_quote_for_match(raw: &str) -> String {
    let sanitized = sanitize_quote_text(raw);
    let mut stage1 = String::with_capacity(sanitized.len());
    let chars: Vec<char> = sanitized.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            '\u{201C}' | '\u{201D}' | '\u{201E}' => {
                stage1.push('"');
                i += 1;
            }
            '\u{2018}' | '\u{2019}' | '\u{201A}' => {
                stage1.push('\'');
                i += 1;
            }
            '\u{2014}' | '\u{2013}' => {
                stage1.push('-');
                i += 1;
            }
            '\u{2026}' => {
                stage1.push_str("...");
                i += 1;
            }
            '-' => {
                if i + 2 < chars.len() && chars[i + 1] == '-' && chars[i + 2] == '-' {
                    stage1.push('-');
                    i += 3;
                } else if i + 1 < chars.len() && chars[i + 1] == '-' {
                    stage1.push('-');
                    i += 2;
                } else {
                    stage1.push('-');
                    i += 1;
                }
            }
            _ => {
                stage1.push(c);
                i += 1;
            }
        }
    }

    let mut stage2 = String::with_capacity(stage1.len());
    let s1: Vec<char> = stage1.chars().collect();
    let mut j = 0;
    while j < s1.len() {
        if s1[j].is_whitespace() {
            let mut k = j + 1;
            while k < s1.len() && s1[k].is_whitespace() {
                k += 1;
            }
            if k < s1.len() && is_punct_trim_target(s1[k]) {
                j = k;
                continue;
            }
            stage2.push(' ');
            j = k;
        } else {
            stage2.push(s1[j]);
            j += 1;
        }
    }
    collapse_whitespace(&stage2).trim().to_string()
}

fn decode_named_entity(name: &str) -> Option<&'static str> {
    match name {
        "nbsp" => Some(" "),
        "amp" => Some("&"),
        "lt" => Some("<"),
        "gt" => Some(">"),
        "quot" => Some("\""),
        "apos" => Some("'"),
        "mdash" => Some("\u{2014}"),
        "ndash" => Some("\u{2013}"),
        "hellip" => Some("\u{2026}"),
        "lsquo" => Some("\u{2018}"),
        "rsquo" => Some("\u{2019}"),
        "ldquo" => Some("\u{201C}"),
        "rdquo" => Some("\u{201D}"),
        _ => None,
    }
}

fn decode_html_entities(raw: &str) -> String {
    if !raw.contains('&') {
        return raw.to_string();
    }
    let bytes = raw.as_bytes();
    let mut out = String::with_capacity(raw.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'&'
            && let Some(rel_semi) = raw[i + 1..].find(';')
            && (2..=10).contains(&rel_semi)
        {
            let body = &raw[i + 1..i + 1 + rel_semi];
            let decoded = if let Some(hex) =
                body.strip_prefix("#x").or_else(|| body.strip_prefix("#X"))
            {
                if !hex.is_empty() && hex.len() <= 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                    u32::from_str_radix(hex, 16)
                        .ok()
                        .filter(|&cp| cp > 0 && cp <= 0x10_FFFF)
                        .and_then(char::from_u32)
                        .map(|c| c.to_string())
                } else {
                    None
                }
            } else if let Some(dec) = body.strip_prefix('#') {
                if !dec.is_empty() && dec.len() <= 7 && dec.bytes().all(|b| b.is_ascii_digit()) {
                    dec.parse::<u32>()
                        .ok()
                        .filter(|&cp| cp > 0 && cp <= 0x10_FFFF)
                        .and_then(char::from_u32)
                        .map(|c| c.to_string())
                } else {
                    None
                }
            } else if body.bytes().all(|b| b.is_ascii_alphabetic()) {
                decode_named_entity(body).map(str::to_string)
            } else {
                None
            };
            if let Some(repl) = decoded {
                out.push_str(&repl);
                i += rel_semi + 2;
                continue;
            }
        }
        let ch = raw[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn find_tag_end_quote_aware(html: &str, start: usize) -> Option<usize> {
    let bytes = html.as_bytes();
    let mut quote: u8 = 0;
    let mut i = start + 1;
    while i < bytes.len() {
        let b = bytes[i];
        if quote != 0 {
            if b == quote {
                quote = 0;
            }
        } else if b == b'"' || b == b'\'' {
            quote = b;
        } else if b == b'>' {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn read_tag_attr_value(tag_inner: &str, attr_name: &str) -> Option<String> {
    let bytes = tag_inner.as_bytes();
    let target = attr_name.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let name_start = i;
        while i < bytes.len()
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'='
            && bytes[i] != b'>'
        {
            i += 1;
        }
        let name = &bytes[name_start..i];
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let mut val_slice: Option<&str> = None;
        if i < bytes.len() && bytes[i] == b'=' {
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < bytes.len() && (bytes[i] == b'"' || bytes[i] == b'\'') {
                let q = bytes[i];
                i += 1;
                let vs = i;
                while i < bytes.len() && bytes[i] != q {
                    i += 1;
                }
                val_slice = Some(&tag_inner[vs..i]);
                if i < bytes.len() {
                    i += 1;
                }
            } else {
                let vs = i;
                while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' {
                    i += 1;
                }
                val_slice = Some(&tag_inner[vs..i]);
            }
        }
        if name.eq_ignore_ascii_case(target)
            && let Some(v) = val_slice
        {
            return Some(decode_html_entities(v));
        }
    }
    None
}

fn is_block_or_break_tag(name: &str) -> bool {
    matches!(
        name,
        "p" | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "blockquote"
            | "li"
            | "div"
            | "tr"
            | "td"
            | "th"
            | "dt"
            | "dd"
            | "br"
            | "hr"
    )
}

fn is_footnote_container_open(name: &str, rest: &str) -> bool {
    if name != "section" && name != "aside" {
        return false;
    }
    if let Some(id) = read_tag_attr_value(rest, "id") {
        let lower = id.to_ascii_lowercase();
        if lower.starts_with("k-fn-") || lower.starts_with("fn-") {
            return true;
        }
    }
    if let Some(cls) = read_tag_attr_value(rest, "class")
        && cls
            .split_whitespace()
            .any(|tok| tok == "kp-footnotes" || tok == "footnotes")
    {
        return true;
    }
    false
}

fn is_footnote_anchor_open(name: &str, rest: &str) -> bool {
    if name != "a" {
        return false;
    }
    read_tag_attr_value(rest, "href").is_some_and(|href| {
        let lower = href.trim().to_ascii_lowercase();
        lower.starts_with("#k-fn-") || lower.starts_with("#fn-")
    })
}

fn is_footnote_sup_ref(html: &str, sup_end_idx: usize) -> bool {
    let rest = &html[sup_end_idx + 1..];
    let Some(close_rel) = rest.find("</sup>") else {
        return false;
    };
    let inner = &rest[..close_rel];
    let Some(a_start) = inner.find("<a") else {
        return false;
    };
    let Some(a_end) = find_tag_end_quote_aware(inner, a_start) else {
        return false;
    };
    read_tag_attr_value(&inner[a_start + 2..a_end], "href").is_some_and(|href| {
        let lower = href.trim().to_ascii_lowercase();
        lower.starts_with("#k-fn-") || lower.starts_with("#fn-")
    })
}

struct TagToken<'a> {
    is_closing: bool,
    is_self_closing: bool,
    name: String,
    rest: &'a str,
}

fn parse_tag_token(tag_inner: &str) -> Option<TagToken<'_>> {
    let trimmed = tag_inner.trim();
    if trimmed.is_empty() {
        return None;
    }
    let (is_closing, body) = match trimmed.strip_prefix('/') {
        Some(rest) => (true, rest.trim()),
        None => (false, trimmed),
    };
    let (is_self_closing, clean) = if !is_closing {
        match body.strip_suffix('/') {
            Some(rest) => (true, rest.trim()),
            None => (false, body),
        }
    } else {
        (false, body)
    };
    let mut name_end = 0;
    for (idx, b) in clean.bytes().enumerate() {
        if idx == 0 {
            if !b.is_ascii_alphabetic() {
                return None;
            }
            name_end = 1;
        } else if b.is_ascii_alphanumeric() {
            name_end = idx + 1;
        } else {
            break;
        }
    }
    if name_end == 0 {
        return None;
    }
    Some(TagToken {
        is_closing,
        is_self_closing,
        name: clean[..name_end].to_ascii_lowercase(),
        rest: &clean[name_end..],
    })
}

#[must_use]
pub fn extract_canonical_quote_text(canonical_html: &str) -> String {
    let mut parts = String::with_capacity(canonical_html.len());
    let mut skip_stack: Vec<String> = Vec::new();
    let mut pos = 0;

    while pos < canonical_html.len() {
        let Some(lt_rel) = canonical_html[pos..].find('<') else {
            if skip_stack.is_empty() {
                parts.push_str(&decode_html_entities(&canonical_html[pos..]));
            }
            break;
        };
        let lt = pos + lt_rel;
        if lt > pos && skip_stack.is_empty() {
            parts.push_str(&decode_html_entities(&canonical_html[pos..lt]));
        }
        let Some(gt) = find_tag_end_quote_aware(canonical_html, lt) else {
            break;
        };
        let token = parse_tag_token(&canonical_html[lt + 1..gt]);
        pos = gt + 1;
        let Some(token) = token else {
            continue;
        };

        if let Some(top) = skip_stack.last().cloned() {
            if !token.is_closing && !token.is_self_closing && token.name == top {
                skip_stack.push(top);
            } else if token.is_closing && token.name == top {
                skip_stack.pop();
            }
            continue;
        }

        if !token.is_closing && !token.is_self_closing {
            if matches!(token.name.as_str(), "pre" | "figure") {
                skip_stack.push(token.name);
                parts.push(' ');
                continue;
            }
            if matches!(token.name.as_str(), "rt" | "rp") {
                skip_stack.push(token.name);
                continue;
            }
            if is_footnote_container_open(&token.name, token.rest) {
                skip_stack.push(token.name);
                parts.push(' ');
                continue;
            }
            if is_footnote_anchor_open(&token.name, token.rest)
                || (token.name == "sup" && is_footnote_sup_ref(canonical_html, gt))
            {
                skip_stack.push(token.name);
                continue;
            }
        }

        if is_block_or_break_tag(&token.name) {
            parts.push(' ');
        }
    }

    sanitize_quote_text(&parts)
}

struct MappedChar {
    ch: char,
    utf16_start: usize,
    utf16_end: usize,
}

fn build_normalized_index(canonical_text: &str) -> (Vec<char>, Vec<(usize, usize)>) {
    let mut raw_chars: Vec<MappedChar> = Vec::with_capacity(canonical_text.len());
    let mut u16_pos = 0usize;
    for ch in canonical_text.chars() {
        let len16 = ch.len_utf16();
        let start = u16_pos;
        u16_pos += len16;
        if is_invisible_control(ch) && !ch.is_whitespace() {
            continue;
        }
        raw_chars.push(MappedChar {
            ch,
            utf16_start: start,
            utf16_end: u16_pos,
        });
    }

    let mut stage1: Vec<MappedChar> = Vec::with_capacity(raw_chars.len());
    let mut i = 0;
    while i < raw_chars.len() {
        let mc = &raw_chars[i];
        match mc.ch {
            '\u{201C}' | '\u{201D}' | '\u{201E}' => {
                stage1.push(MappedChar {
                    ch: '"',
                    utf16_start: mc.utf16_start,
                    utf16_end: mc.utf16_end,
                });
                i += 1;
            }
            '\u{2018}' | '\u{2019}' | '\u{201A}' => {
                stage1.push(MappedChar {
                    ch: '\'',
                    utf16_start: mc.utf16_start,
                    utf16_end: mc.utf16_end,
                });
                i += 1;
            }
            '\u{2014}' | '\u{2013}' => {
                stage1.push(MappedChar {
                    ch: '-',
                    utf16_start: mc.utf16_start,
                    utf16_end: mc.utf16_end,
                });
                i += 1;
            }
            '\u{2026}' => {
                for _ in 0..3 {
                    stage1.push(MappedChar {
                        ch: '.',
                        utf16_start: mc.utf16_start,
                        utf16_end: mc.utf16_end,
                    });
                }
                i += 1;
            }
            '-' => {
                if i + 2 < raw_chars.len()
                    && raw_chars[i + 1].ch == '-'
                    && raw_chars[i + 2].ch == '-'
                {
                    stage1.push(MappedChar {
                        ch: '-',
                        utf16_start: mc.utf16_start,
                        utf16_end: raw_chars[i + 2].utf16_end,
                    });
                    i += 3;
                } else if i + 1 < raw_chars.len() && raw_chars[i + 1].ch == '-' {
                    stage1.push(MappedChar {
                        ch: '-',
                        utf16_start: mc.utf16_start,
                        utf16_end: raw_chars[i + 1].utf16_end,
                    });
                    i += 2;
                } else {
                    stage1.push(MappedChar {
                        ch: '-',
                        utf16_start: mc.utf16_start,
                        utf16_end: mc.utf16_end,
                    });
                    i += 1;
                }
            }
            _ => {
                stage1.push(MappedChar {
                    ch: mc.ch,
                    utf16_start: mc.utf16_start,
                    utf16_end: mc.utf16_end,
                });
                i += 1;
            }
        }
    }

    let mut norm_chars: Vec<char> = Vec::with_capacity(stage1.len());
    let mut spans: Vec<(usize, usize)> = Vec::with_capacity(stage1.len());
    let mut j = 0;
    while j < stage1.len() {
        if stage1[j].ch.is_whitespace() {
            let ws_start = stage1[j].utf16_start;
            let mut k = j + 1;
            while k < stage1.len() && stage1[k].ch.is_whitespace() {
                k += 1;
            }
            if !norm_chars.is_empty() && k < stage1.len() && !is_punct_trim_target(stage1[k].ch) {
                norm_chars.push(' ');
                spans.push((ws_start, stage1[k - 1].utf16_end));
            }
            j = k;
        } else {
            norm_chars.push(stage1[j].ch);
            spans.push((stage1[j].utf16_start, stage1[j].utf16_end));
            j += 1;
        }
    }
    (norm_chars, spans)
}

fn slice_utf16_range(text: &str, start_u16: usize, end_u16: usize) -> Option<&str> {
    let mut u16_pos = 0usize;
    let mut byte_start: Option<usize> = None;
    let mut byte_end: Option<usize> = None;
    for (byte_idx, ch) in text.char_indices() {
        if u16_pos == start_u16 {
            byte_start = Some(byte_idx);
        }
        u16_pos += ch.len_utf16();
        if u16_pos == end_u16 {
            byte_end = Some(byte_idx + ch.len_utf8());
            break;
        }
    }
    if start_u16 == end_u16 {
        return None;
    }
    Some(&text[byte_start?..byte_end?])
}

#[must_use]
pub fn find_canonical_quote_span(
    canonical_text: &str,
    selected_quote: &str,
) -> Option<CanonicalQuoteSpan> {
    let query_norm = normalize_quote_for_match(selected_quote);
    if query_norm.is_empty() {
        return None;
    }
    let needle: Vec<char> = query_norm.chars().collect();
    let (haystack, spans) = build_normalized_index(canonical_text);
    if needle.len() > haystack.len() {
        return None;
    }
    for (pos, win) in haystack.windows(needle.len()).enumerate() {
        if win != needle.as_slice() {
            continue;
        }
        let start_u16 = spans[pos].0;
        let end_u16 = spans[pos + needle.len() - 1].1;
        let Some(raw_slice) = slice_utf16_range(canonical_text, start_u16, end_u16) else {
            continue;
        };
        let trimmed = raw_slice.trim();
        if trimmed.is_empty() || trimmed.chars().count() > MAX_QUOTE_LINK_CHARS {
            continue;
        }
        if normalize_quote_for_match(trimmed) != query_norm {
            continue;
        }
        let lead_trim_u16: usize = raw_slice
            .chars()
            .take_while(|c| c.is_whitespace())
            .map(char::len_utf16)
            .sum();
        let final_start = start_u16 + lead_trim_u16;
        let final_len: usize = trimmed.chars().map(char::len_utf16).sum();
        let quote_sha256 = sha256_hex(trimmed.as_bytes());
        return Some(CanonicalQuoteSpan {
            start_utf16: u32::try_from(final_start).ok()?,
            length_utf16: u32::try_from(final_len).ok()?,
            quote_text: trimmed.to_string(),
            quote_sha256,
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn golden_html_extraction_matches_server_v1() {
        let cases: &[(&str, &str)] = &[
            ("<p>The lamp went out.</p>", "The lamp went out."),
            (
                "<p>The lamp went out.</p><p>She waited.</p>",
                "The lamp went out. She waited.",
            ),
            (
                "<p>First line.<br>Second line.</p>",
                "First line. Second line.",
            ),
            (
                "<p>First line.<br/>Second line.</p>",
                "First line. Second line.",
            ),
            (
                "<p>She said <em>never</em> and <strong>stayed</strong>.</p>",
                "She said never and stayed.",
            ),
            (
                "<p>A <span class=\"kp-a\"><i>quiet</i> <b>harbour</b></span> waited.</p>",
                "A quiet harbour waited.",
            ),
            ("<p>Line one\u{0085}Line two</p>", "Line one Line two"),
            (
                "<p>Before <img src=\"/_assets/a\" alt=\"a > b\"> after.</p>",
                "Before after.",
            ),
            (
                "<p>Before <a href='#k-h-1' title='x > y'>link</a> after.</p>",
                "Before link after.",
            ),
            (
                "<p>&ldquo;Hello&rdquo; &mdash; &lsquo;world&rsquo; &amp; &lt;more&gt; &hellip;</p>",
                "“Hello” — ‘world’ & <more> …",
            ),
            ("<p>One&#8212;two&#160;three.</p>", "One—two three."),
            ("<p>Alpha&#x2019;s &#x2014; beta.</p>", "Alpha’s — beta."),
            ("<p>Salt&nbsp;&nbsp;flats.</p>", "Salt flats."),
            (
                "<p>Before.</p><pre><code>let x = 1;</code></pre><p>After.</p>",
                "Before. After.",
            ),
            (
                "<p>Before.</p><figure><img src=\"/_assets/a\" alt=\"x\"><figcaption>Caption</figcaption></figure><p>After.</p>",
                "Before. After.",
            ),
            (
                "<p>Body text.</p><section id=\"k-fn-1\"><p>Footnote body.</p></section>",
                "Body text.",
            ),
            (
                "<p>Body text.</p><aside id=\"fn-notes\"><p>Note text.</p></aside>",
                "Body text.",
            ),
            (
                "<p>Sentence.<a href=\"#k-fn-1\">1</a> Next.</p>",
                "Sentence. Next.",
            ),
            (
                "<p>Sentence.<a href=\"#fn-2\">[2]</a> Next.</p>",
                "Sentence. Next.",
            ),
            (
                "<p>Read <a href=\"/c/n_2\">chapter two</a> now.</p>",
                "Read chapter two now.",
            ),
            (
                "<h2>Title</h2><blockquote><p>Quoted prose.</p></blockquote>",
                "Title Quoted prose.",
            ),
            (
                "<table><tr><td>Row A</td><td>Row B</td></tr></table>",
                "Row A Row B",
            ),
            (
                "<p><ruby>漢字<rp>(</rp><rt>かんじ</rt><rp>)</rp></ruby> text.</p>",
                "漢字 text.",
            ),
            (
                "<p>Soft\u{200B}word\u{202E}mark\u{FEFF}end.</p>",
                "Softwordmarkend.",
            ),
            (
                "<p>Lampu di pelabuhan padam — 静かな夜.</p>",
                "Lampu di pelabuhan padam — 静かな夜.",
            ),
            (
                "<p>Lantern 🏮 glowed brightly.</p>",
                "Lantern 🏮 glowed brightly.",
            ),
        ];

        for &(html, expected) in cases {
            assert_eq!(extract_canonical_quote_text(html), expected, "html: {html}");
        }
    }

    #[test]
    fn finds_utf16_spans_across_paragraphs_entities_and_surrogates() {
        let canonical = "Lantern 🏮 — “Wait…” She stepped out. The door closed.";
        let span = find_canonical_quote_span(canonical, "🏮 -- \"Wait...\"\n\nShe stepped out.")
            .expect("should match across punctuation and paragraph breaks");
        assert_eq!(span.quote_text, "🏮 — “Wait…” She stepped out.");
        assert_eq!(span.start_utf16, 8);
        assert_eq!(
            span.length_utf16 as usize,
            span.quote_text.encode_utf16().count()
        );
        assert_eq!(span.quote_sha256, sha256_hex(span.quote_text.as_bytes()));
    }

    #[test]
    fn rejects_partial_ellipsis_match_and_selects_exact_passage() {
        let canonical = "Wait… Then she said Wait.";
        let span = find_canonical_quote_span(canonical, "Wait.")
            .expect("should skip partial ellipsis and match exact Wait.");
        assert_eq!(span.quote_text, "Wait.");
        assert_eq!(span.start_utf16, 20);
        assert_eq!(span.length_utf16, 5);
        assert!(find_canonical_quote_span("Wait…", "Wait.").is_none());
    }

    #[test]
    fn rejects_unpublished_canary_and_overlong_quotes() {
        let canonical = "The harbour lights dimmed at dusk.";
        assert!(find_canonical_quote_span(canonical, "SECRET_LOCAL_CANARY").is_none());
        let long = "a".repeat(MAX_QUOTE_LINK_CHARS + 1);
        assert!(find_canonical_quote_span(&long, &long).is_none());
    }
}
