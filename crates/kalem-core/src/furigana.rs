use std::ops::Range;

pub const MAX_BASE_CHARS: usize = 32;
pub const MAX_READING_CHARS: usize = 64;
pub const RUBY_OPEN: char = '\u{FDD4}';
pub const RUBY_CLOSE: char = '\u{FDD5}';

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FuriganaSpan {
    pub from: usize,
    pub to: usize,
    pub base: Range<usize>,
    pub reading: Range<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RubyEntry {
    pub base: String,
    pub reading: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BaseProjection {
    pub text: String,
    pub orig_byte: Vec<usize>,
    pub spans: Vec<FuriganaSpan>,
    pub span_of_proj_byte: Vec<Option<usize>>,
}

impl BaseProjection {
    pub fn orig_range(&self, proj_start: usize, proj_end: usize) -> Option<Range<usize>> {
        if proj_start >= proj_end || proj_end > self.orig_byte.len() {
            return None;
        }
        let start = self.orig_byte[proj_start];
        let end = self.orig_byte[proj_end - 1] + 1;
        Some(start..end)
    }

    pub fn crosses_ruby_boundary(&self, proj_start: usize, proj_end: usize) -> bool {
        if proj_start >= proj_end || proj_end > self.span_of_proj_byte.len() {
            return false;
        }
        let first_span = self.span_of_proj_byte[proj_start];
        for s in &self.span_of_proj_byte[proj_start..proj_end] {
            if *s != first_span {
                return true;
            }
        }
        if let Some(span_idx) = first_span {
            let expected_start = self.orig_byte[proj_start];
            let expected_end = self.orig_byte[proj_end - 1] + 1;
            if expected_end - expected_start != proj_end - proj_start {
                return true;
            }
            let sp = &self.spans[span_idx];
            if expected_start < sp.base.start || expected_end > sp.base.end {
                return true;
            }
        }
        false
    }

    pub fn touches_ruby(&self, proj_start: usize, proj_end: usize) -> bool {
        if proj_start >= proj_end || proj_end > self.span_of_proj_byte.len() {
            return false;
        }
        self.span_of_proj_byte[proj_start..proj_end]
            .iter()
            .any(Option::is_some)
    }
}

pub fn is_escaped_at(text: &str, pos: usize) -> bool {
    let bytes = text.as_bytes();
    let mut count = 0usize;
    let mut i = pos;
    while i > 0 && bytes[i - 1] == b'\\' {
        count += 1;
        i -= 1;
    }
    count % 2 == 1
}

pub fn is_valid_ruby_base(base: &str) -> bool {
    is_valid_part(base, MAX_BASE_CHARS)
        && !matches!(
            base.as_bytes().get(..2),
            Some(b"--" | b"++" | b"~~" | b"==" | b">>")
        )
}

pub fn is_critic_prefix(rest: &str) -> bool {
    let b = rest.as_bytes();
    b.len() >= 3
        && b[0] == b'{'
        && matches!(
            (b[1], b[2]),
            (b'+', b'+') | (b'-', b'-') | (b'~', b'~') | (b'=', b'=') | (b'>', b'>')
        )
}

pub fn is_valid_part(part: &str, max_chars: usize) -> bool {
    if part.is_empty() {
        return false;
    }
    let mut count = 0usize;
    let mut first = None;
    let mut last = None;
    for ch in part.chars() {
        if matches!(ch, '{' | '}' | '|' | '\n' | '\r' | '\0') {
            return false;
        }
        if first.is_none() {
            first = Some(ch);
        }
        last = Some(ch);
        count += 1;
        if count > max_chars {
            return false;
        }
    }
    let (Some(f), Some(l)) = (first, last) else {
        return false;
    };
    !f.is_whitespace() && !l.is_whitespace()
}

pub fn parse_at(text: &str, pos: usize) -> Option<FuriganaSpan> {
    let rest = text.get(pos..)?;
    if !rest.starts_with('{') || is_escaped_at(text, pos) || is_critic_prefix(rest) {
        return None;
    }
    let mut pipe: Option<usize> = None;
    let mut close: Option<usize> = None;
    let mut chars = rest[1..].char_indices();
    let mut count = 0usize;
    for (rel, ch) in &mut chars {
        if matches!(ch, '\n' | '\r' | '\0' | '{') {
            return None;
        }
        if ch == '|' {
            if pipe.is_some() {
                return None;
            }
            pipe = Some(pos + 1 + rel);
            count = 0;
            continue;
        }
        if ch == '}' {
            close = Some(pos + 1 + rel);
            break;
        }
        count += 1;
        let limit = if pipe.is_none() {
            MAX_BASE_CHARS
        } else {
            MAX_READING_CHARS
        };
        if count > limit {
            return None;
        }
    }
    let pipe_pos = pipe?;
    let close_pos = close?;
    let base_range = (pos + 1)..pipe_pos;
    let reading_range = (pipe_pos + 1)..close_pos;
    if !is_valid_part(&text[base_range.clone()], MAX_BASE_CHARS)
        || !is_valid_part(&text[reading_range.clone()], MAX_READING_CHARS)
    {
        return None;
    }
    Some(FuriganaSpan {
        from: pos,
        to: close_pos + 1,
        base: base_range,
        reading: reading_range,
    })
}

pub fn has_han(s: &str) -> bool {
    s.chars().any(|c| {
        matches!(
            c as u32,
            0x3005 | 0x3007 | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x3134F
        )
    })
}

pub fn is_kana_only(s: &str) -> bool {
    let mut saw_kana = false;
    for c in s.chars() {
        let u = c as u32;
        let kana = matches!(u, 0x3041..=0x3096 | 0x30A1..=0x30FA | 0x30FC | 0x31F0..=0x31FF);
        if kana {
            saw_kana = true;
        } else if !(c.is_whitespace() || matches!(c, '・' | '·' | 'ー' | 'ヽ' | 'ヾ' | 'ゝ' | 'ゞ'))
        {
            return false;
        }
    }
    saw_kana
}

pub fn html_lang_attrs(base: &str, reading: &str, book_lang: &str) -> (&'static str, &'static str) {
    let is_ja_book = book_lang.eq_ignore_ascii_case("ja")
        || book_lang
            .get(..3)
            .is_some_and(|p| p.eq_ignore_ascii_case("ja-"));
    if is_ja_book || !is_kana_only(reading) {
        return ("", "");
    }
    if has_han(base) || is_kana_only(base) {
        (" lang=\"ja\"", "")
    } else {
        ("", " lang=\"ja\"")
    }
}

pub fn strip_ruby_nonchars(s: &str) -> String {
    if !s.contains([RUBY_OPEN, RUBY_CLOSE]) {
        return s.to_owned();
    }
    s.chars()
        .filter(|&c| c != RUBY_OPEN && c != RUBY_CLOSE)
        .collect()
}

pub fn spans(text: &str) -> Vec<FuriganaSpan> {
    let mut out = Vec::new();
    scan_outside_opaque(text, &mut |sp| out.push(sp));
    out
}

pub fn strip_to_base(text: &str) -> String {
    let found = spans(text);
    if found.is_empty() {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut cur = 0usize;
    for sp in found {
        out.push_str(&text[cur..sp.from]);
        out.push_str(&text[sp.base]);
        cur = sp.to;
    }
    out.push_str(&text[cur..]);
    out
}

pub fn project_base_only(text: &str) -> BaseProjection {
    let found = spans(text);
    let mut out = String::with_capacity(text.len());
    let mut orig_byte = Vec::with_capacity(text.len());
    let mut span_of_proj_byte = Vec::with_capacity(text.len());
    let mut cur = 0usize;
    for (idx, sp) in found.iter().enumerate() {
        append_slice(
            &mut out,
            &mut orig_byte,
            &mut span_of_proj_byte,
            text,
            cur,
            sp.from,
            None,
        );
        append_slice(
            &mut out,
            &mut orig_byte,
            &mut span_of_proj_byte,
            text,
            sp.base.start,
            sp.base.end,
            Some(idx),
        );
        cur = sp.to;
    }
    append_slice(
        &mut out,
        &mut orig_byte,
        &mut span_of_proj_byte,
        text,
        cur,
        text.len(),
        None,
    );
    BaseProjection {
        text: out,
        orig_byte,
        spans: found,
        span_of_proj_byte,
    }
}

fn append_slice(
    out: &mut String,
    orig_byte: &mut Vec<usize>,
    span_of: &mut Vec<Option<usize>>,
    text: &str,
    from: usize,
    to: usize,
    span_idx: Option<usize>,
) {
    out.push_str(&text[from..to]);
    for b in from..to {
        orig_byte.push(b);
        span_of.push(span_idx);
    }
}

pub fn encode_nonchar(text: &str) -> (String, Vec<RubyEntry>) {
    let cleaned = strip_ruby_nonchars(text);
    let found = spans(&cleaned);
    if found.is_empty() {
        return (cleaned, Vec::new());
    }
    let mut out = String::with_capacity(cleaned.len());
    let mut entries = Vec::with_capacity(found.len());
    let mut cur = 0usize;
    for sp in found {
        out.push_str(&cleaned[cur..sp.from]);
        let idx = entries.len();
        entries.push(RubyEntry {
            base: cleaned[sp.base].to_owned(),
            reading: cleaned[sp.reading].to_owned(),
        });
        out.push('{');
        out.push(RUBY_OPEN);
        out.push_str(&format!("{idx:x}"));
        out.push(RUBY_CLOSE);
        out.push('}');
        cur = sp.to;
    }
    out.push_str(&cleaned[cur..]);
    (out, entries)
}

pub fn scrub_sentinels_to_source(s: &str, entries: &[RubyEntry]) -> String {
    if !s.contains(RUBY_OPEN) {
        return s.to_owned();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(pos) = rest.find(RUBY_OPEN) {
        if pos > 0 && rest.as_bytes()[pos - 1] == b'{' {
            let after_open = &rest[pos + RUBY_OPEN.len_utf8()..];
            if let Some(close_rel) = after_open.find(RUBY_CLOSE) {
                let after_close = &after_open[close_rel + RUBY_CLOSE.len_utf8()..];
                if after_close.starts_with('}')
                    && let Ok(idx) = usize::from_str_radix(&after_open[..close_rel], 16)
                    && let Some(entry) = entries.get(idx)
                {
                    out.push_str(&rest[..pos - 1]);
                    out.push('{');
                    out.push_str(&entry.base);
                    out.push('|');
                    out.push_str(&entry.reading);
                    out.push('}');
                    rest = &after_close[1..];
                    continue;
                }
            }
        }
        out.push_str(&rest[..pos]);
        rest = &rest[pos + RUBY_OPEN.len_utf8()..];
    }
    out.push_str(&strip_ruby_nonchars(rest));
    out
}

pub fn split_ruby_sentinels<'a>(s: &'a str, entries: &[RubyEntry]) -> Vec<Result<&'a str, usize>> {
    if !s.contains(RUBY_OPEN) {
        return vec![Ok(s)];
    }
    let mut out = Vec::new();
    let mut rest = s;
    while let Some(pos) = rest.find(RUBY_OPEN) {
        if pos > 0 && rest.as_bytes()[pos - 1] == b'{' {
            let after_open = &rest[pos + RUBY_OPEN.len_utf8()..];
            if let Some(close_rel) = after_open.find(RUBY_CLOSE) {
                let after_close = &after_open[close_rel + RUBY_CLOSE.len_utf8()..];
                if after_close.starts_with('}')
                    && let Ok(idx) = usize::from_str_radix(&after_open[..close_rel], 16)
                    && idx < entries.len()
                {
                    if pos > 1 {
                        out.push(Ok(&rest[..pos - 1]));
                    }
                    out.push(Err(idx));
                    rest = &after_close[1..];
                    continue;
                }
            }
        }
        if pos > 0 {
            out.push(Ok(&rest[..pos]));
        }
        rest = &rest[pos + RUBY_OPEN.len_utf8()..];
    }
    if !rest.is_empty() {
        out.push(Ok(rest));
    }
    out
}

fn fence_start(line: &str) -> Option<(u8, usize)> {
    let lead = line.len() - line.trim_start_matches(' ').len();
    if lead > 3 {
        return None;
    }
    let rest = &line.as_bytes()[lead..];
    let first = *rest.first()?;
    if first != b'`' && first != b'~' {
        return None;
    }
    let len = rest.iter().take_while(|&&b| b == first).count();
    (len >= 3).then_some((first, len))
}

fn is_fence_end(line: &str, ch: u8, min_len: usize) -> bool {
    let lead = line.len() - line.trim_start_matches(' ').len();
    if lead > 3 {
        return false;
    }
    let rest = line[lead..].trim_end_matches(['\r', '\n', ' ', '\t']);
    rest.len() >= min_len && rest.bytes().all(|b| b == ch)
}

fn is_indented_code(line: &str) -> bool {
    line.starts_with("    ") || line.starts_with('\t')
}

fn is_link_def_line(line: &str) -> bool {
    let t = line.trim_start_matches(' ');
    t.starts_with('[')
        && !t.starts_with("[^")
        && t.find("]:").is_some_and(|i| !t[1..i].contains(['[', ']']))
}

fn is_html_block_start(line: &str) -> bool {
    let lead = line.len() - line.trim_start_matches(' ').len();
    if lead > 3 {
        return false;
    }
    let t = &line[lead..];
    t.starts_with("<!--")
        || t.starts_with("<?")
        || t.starts_with("<!")
        || t.starts_with("<pre")
        || t.starts_with("<script")
        || t.starts_with("<style")
}

fn scan_outside_opaque(text: &str, emit: &mut impl FnMut(FuriganaSpan)) {
    let mut fence: Option<(u8, usize)> = None;
    let mut prev_blank = true;
    let mut in_html_comment = false;
    let mut offset = 0usize;

    for raw_line in text.split_inclusive('\n') {
        let line_len = raw_line.len();
        let line = raw_line.trim_end_matches(['\r', '\n']);

        if let Some((ch, min_len)) = fence {
            if is_fence_end(line, ch, min_len) {
                fence = None;
            }
            offset += line_len;
            prev_blank = false;
            continue;
        }
        if let Some(f) = fence_start(line) {
            fence = Some(f);
            offset += line_len;
            prev_blank = false;
            continue;
        }
        if in_html_comment {
            if line.contains("-->") {
                in_html_comment = false;
            }
            offset += line_len;
            prev_blank = false;
            continue;
        }
        if line.trim().is_empty() {
            offset += line_len;
            prev_blank = true;
            continue;
        }
        if prev_blank && is_indented_code(line) {
            offset += line_len;
            continue;
        }
        if is_link_def_line(line) {
            offset += line_len;
            prev_blank = false;
            continue;
        }
        if is_html_block_start(line) {
            if line.trim_start().starts_with("<!--") && !line.contains("-->") {
                in_html_comment = true;
            }
            offset += line_len;
            prev_blank = false;
            continue;
        }

        scan_line_inline(text, offset, offset + line.len(), emit);
        offset += line_len;
        prev_blank = false;
    }
}

fn scan_line_inline(text: &str, start: usize, end: usize, emit: &mut impl FnMut(FuriganaSpan)) {
    let bytes = text.as_bytes();
    let mut i = start;
    while i < end {
        let b = bytes[i];
        if b == b'\\' {
            if i + 1 < end {
                let next_ch = text[i + 1..end].chars().next().unwrap();
                i += 1 + next_ch.len_utf8();
            } else {
                i = end;
            }
            continue;
        }
        if b == b'`' {
            let mut ticks = 0usize;
            while i + ticks < end && bytes[i + ticks] == b'`' {
                ticks += 1;
            }
            if let Some(close) = find_backtick_run(bytes, i + ticks, end, ticks) {
                i = close + ticks;
                continue;
            }
            i += ticks;
            continue;
        }
        if b == b'<'
            && let Some(tag_end) = skip_inline_html_or_autolink(&text[i..end])
        {
            i += tag_end;
            continue;
        }
        if b == b'{' && text[i..end].starts_with("{>>") && !is_escaped_at(text, i) {
            if let Some(rel) = text[i + 3..end].find("<<}") {
                i += 3 + rel + 3;
                continue;
            }
            i += 3;
            continue;
        }
        if b == b'['
            && bytes.get(i + 1) == Some(&b'^')
            && !is_escaped_at(text, i)
            && let Some(rel) = text[i + 2..end].find(']')
        {
            i += 2 + rel + 1;
            continue;
        }
        if b == b']'
            && bytes.get(i + 1) == Some(&b'(')
            && !is_escaped_at(text, i)
            && let Some(dest_end) = skip_link_destination(bytes, i + 2, end)
        {
            i = dest_end;
            continue;
        }
        if b == b'{'
            && let Some(sp) = parse_at(&text[..end], i)
        {
            i = sp.to;
            emit(sp);
            continue;
        }
        let ch = text[i..end].chars().next().unwrap();
        i += ch.len_utf8();
    }
}

fn find_backtick_run(bytes: &[u8], from: usize, end: usize, n: usize) -> Option<usize> {
    let mut i = from;
    while i < end {
        if bytes[i] == b'`' {
            let mut len = 0usize;
            while i + len < end && bytes[i + len] == b'`' {
                len += 1;
            }
            if len == n {
                return Some(i);
            }
            i += len;
        } else {
            i += 1;
        }
    }
    None
}

fn skip_inline_html_or_autolink(s: &str) -> Option<usize> {
    if let Some(rest) = s.strip_prefix("<!--") {
        return rest.find("-->").map(|e| 4 + e + 3);
    }
    let after = s.get(1..)?;
    let first = after.as_bytes().first().copied()?;
    if !(first.is_ascii_alphabetic() || matches!(first, b'/' | b'!' | b'?')) {
        return None;
    }
    let close = after.find('>')?;
    let inner = &after[..close];
    if inner.contains('<') {
        return None;
    }
    if inner.contains(':') || inner.contains('@') || first == b'/' || first == b'!' || first == b'?'
    {
        return Some(1 + close + 1);
    }
    let tag_valid = inner
        .bytes()
        .take_while(|b| b.is_ascii_alphanumeric() || *b == b'-')
        .count()
        > 0;
    tag_valid.then_some(1 + close + 1)
}

fn skip_link_destination(bytes: &[u8], from: usize, end: usize) -> Option<usize> {
    let mut i = from;
    let mut depth = 1usize;
    while i < end {
        match bytes[i] {
            b'\\' => i += 2,
            b'(' => {
                depth += 1;
                i += 1;
            }
            b')' => {
                depth -= 1;
                i += 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => i += 1,
        }
    }
    None
}
