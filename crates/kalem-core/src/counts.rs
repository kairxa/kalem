use unicode_segmentation::UnicodeSegmentation;

use crate::model::Counts;

pub fn count(body: &str) -> Counts {
    let text = accepted_text(body);
    Counts {
        words: words(&text),
        chars: chars(&text),
    }
}

pub fn count_plain(text: &str) -> Counts {
    Counts {
        words: words(text),
        chars: chars(text),
    }
}

pub fn accepted_text(body: &str) -> String {
    let body = crate::critic::resolve(body, false);
    let mut out = String::with_capacity(body.len());
    let mut fence: Option<(char, usize)> = None;
    let mut prev_para = false;
    for raw in body.lines() {
        let line = raw.trim_end_matches('\r');
        if let Some((ch, len)) = fence {
            if fence_marker(line).is_some_and(|(c, n, info)| c == ch && n >= len && info.is_empty())
            {
                fence = None;
            } else {
                push_line(&mut out, line);
            }
            continue;
        }
        if let Some((c, n, _)) = fence_marker(line) {
            fence = Some((c, n));
            prev_para = false;
            continue;
        }
        let line = strip_containers(line);
        let trimmed = line.trim();
        if trimmed.is_empty() || is_break(trimmed) || is_link_definition(trimmed) {
            prev_para = false;
            continue;
        }
        if prev_para && is_setext_underline(trimmed) {
            prev_para = false;
            continue;
        }
        let (line, heading) = strip_atx(line);
        let line = strip_footnote_definition(line);
        inline(line, &mut out);
        out.push('\n');
        prev_para = !heading;
    }
    out
}

fn push_line(out: &mut String, line: &str) {
    out.push_str(line);
    out.push('\n');
}

fn words(text: &str) -> u32 {
    let mut n = 0;
    for token in text.split(|c: char| c.is_whitespace() || matches!(c, '—' | '–' | '…')) {
        let mut has_alnum = false;
        for c in token.chars() {
            if is_cjk(c) {
                n += 1 + u32::from(has_alnum);
                has_alnum = false;
            } else if c.is_alphanumeric() {
                has_alnum = true;
            }
        }
        n += u32::from(has_alnum);
    }
    n
}

fn chars(text: &str) -> u32 {
    if text.is_ascii() {
        return text
            .bytes()
            .filter(|&b| !matches!(b, b'\t'..=b'\r' | b' '))
            .count() as u32;
    }
    text.graphemes(true)
        .filter(|g| !g.chars().all(|c| c.is_whitespace() || is_noncharacter(c)))
        .count() as u32
}

fn is_noncharacter(c: char) -> bool {
    ('\u{FDD0}'..='\u{FDEF}').contains(&c)
}

pub(crate) fn is_cjk(c: char) -> bool {
    matches!(c as u32,
        0x3005 | 0x3007
        | 0x3040..=0x30FF
        | 0x31F0..=0x31FF
        | 0x3400..=0x4DBF
        | 0x4E00..=0x9FFF
        | 0xF900..=0xFAFF
        | 0xFF66..=0xFF9F
        | 0x20000..=0x3134F)
}

fn indent3(line: &str) -> Option<&str> {
    let spaces = line.len() - line.trim_start_matches(' ').len();
    (spaces <= 3).then(|| &line[spaces..])
}

fn fence_marker(line: &str) -> Option<(char, usize, &str)> {
    let s = indent3(line)?;
    let c = s.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let n = s.len() - s.trim_start_matches(c).len();
    (n >= 3).then(|| (c, n, s[n..].trim()))
}

fn strip_containers(mut line: &str) -> &str {
    loop {
        let Some(s) = indent3(line) else {
            return line;
        };
        if let Some(rest) = s.strip_prefix('>') {
            line = rest.strip_prefix(' ').unwrap_or(rest);
            continue;
        }
        if let Some(rest) = list_marker(s) {
            line = strip_task(rest);
            continue;
        }
        return line;
    }
}

fn list_marker(s: &str) -> Option<&str> {
    if is_break(s.trim()) {
        return None;
    }
    let digits = s.len() - s.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let marker = match s.as_bytes().first()? {
        b'-' | b'*' | b'+' => 1,
        _ if (1..=9).contains(&digits) && matches!(s.as_bytes().get(digits), Some(b'.' | b')')) => {
            digits + 1
        }
        _ => return None,
    };
    let rest = &s[marker..];
    if rest.is_empty() {
        Some(rest)
    } else if rest.starts_with([' ', '\t']) {
        Some(&rest[1..])
    } else {
        None
    }
}

fn strip_task(s: &str) -> &str {
    for box_ in ["[ ] ", "[x] ", "[X] "] {
        if let Some(rest) = s.strip_prefix(box_) {
            return rest;
        }
    }
    s
}

fn is_break(s: &str) -> bool {
    let Some(c) = s.chars().next().filter(|c| matches!(c, '*' | '-' | '_')) else {
        return false;
    };
    s.chars().all(|x| x == c || x == ' ' || x == '\t') && s.chars().filter(|&x| x == c).count() >= 3
}

fn is_setext_underline(s: &str) -> bool {
    let s = s.trim_end();
    !s.is_empty() && (s.chars().all(|c| c == '=') || s.chars().all(|c| c == '-'))
}

fn is_link_definition(s: &str) -> bool {
    s.starts_with('[')
        && !s.starts_with("[^")
        && s.find("]:").is_some_and(|i| !s[1..i].contains(['[', ']']))
}

fn strip_atx(line: &str) -> (&str, bool) {
    let Some(s) = indent3(line) else {
        return (line, false);
    };
    let level = s.len() - s.trim_start_matches('#').len();
    let rest = &s[level..];
    if !(1..=6).contains(&level) || !(rest.is_empty() || rest.starts_with([' ', '\t'])) {
        return (line, false);
    }
    let rest = rest.trim();
    let closed = rest.trim_end_matches('#');
    let rest = if closed.is_empty() || closed.ends_with([' ', '\t']) {
        closed.trim_end()
    } else {
        rest
    };
    (rest, true)
}

fn strip_footnote_definition(line: &str) -> &str {
    let s = line.trim_start();
    if s.starts_with("[^")
        && let Some(i) = s.find("]:")
    {
        return s[i + 2..].trim_start();
    }
    line
}

fn inline(s: &str, out: &mut String) {
    let c: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < c.len() {
        match c[i] {
            '\\' => {
                match c.get(i + 1) {
                    Some(&n) if n.is_ascii_punctuation() => out.push(n),
                    Some(&n) => {
                        out.push('\\');
                        out.push(n);
                    }
                    None => {}
                }
                i += 2;
            }
            '`' => {
                let n = run(&c, i, '`');
                match find_run(&c, i + n, '`', n) {
                    Some(end) => {
                        out.extend(&c[i + n..end]);
                        i = end + n;
                    }
                    None => {
                        out.extend(&c[i..i + n]);
                        i += n;
                    }
                }
            }
            '!' if c.get(i + 1) == Some(&'[') => match link(&c, i + 1) {
                Some((_, end)) => i = end,
                None => {
                    out.push('!');
                    i += 1;
                }
            },
            '[' if c.get(i + 1) == Some(&'^') => match close_bracket(&c, i) {
                Some(end) => i = end + 1,
                None => {
                    out.push('[');
                    i += 1;
                }
            },
            '[' => match link(&c, i) {
                Some((text, end)) => {
                    inline(&c[text.0..text.1].iter().collect::<String>(), out);
                    i = end;
                }
                None => {
                    out.push('[');
                    i += 1;
                }
            },
            '<' => match tag_end(&c, i) {
                Some(end) => i = end,
                None => {
                    out.push('<');
                    i += 1;
                }
            },
            ch @ ('*' | '_' | '~') => {
                let n = run(&c, i, ch);
                let before = i.checked_sub(1).map(|j| c[j]);
                let after = c.get(i + n).copied();
                if !is_delimiter(ch, n, before, after) {
                    out.extend(&c[i..i + n]);
                }
                i += n;
            }
            '{' => {
                let lim = (i + 100).min(c.len());
                let mut tail = String::with_capacity(lim - i);
                for &ch in &c[i..lim] {
                    if ch == '\n' || ch == '\r' {
                        break;
                    }
                    tail.push(ch);
                    if ch == '}' {
                        break;
                    }
                }
                if let Some(sp) = crate::furigana::parse_at(&tail, 0) {
                    let base = &tail[sp.base];
                    out.push_str(base);
                    i += tail[..sp.to].chars().count();
                } else {
                    out.push('{');
                    i += 1;
                }
            }
            ch => {
                out.push(ch);
                i += 1;
            }
        }
    }
}

fn run(c: &[char], i: usize, ch: char) -> usize {
    c[i..].iter().take_while(|&&x| x == ch).count()
}

fn find_run(c: &[char], from: usize, ch: char, n: usize) -> Option<usize> {
    let mut i = from;
    while i < c.len() {
        if c[i] == ch {
            let len = run(c, i, ch);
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

fn is_delimiter(ch: char, n: usize, before: Option<char>, after: Option<char>) -> bool {
    let solid = |x: Option<char>| x.is_some_and(|x| !x.is_whitespace());
    if !solid(before) && !solid(after) {
        return false;
    }
    match ch {
        '_' => {
            !(before.is_some_and(char::is_alphanumeric) && after.is_some_and(char::is_alphanumeric))
        }
        '~' => n <= 2,
        _ => true,
    }
}

fn close_bracket(c: &[char], open: usize) -> Option<usize> {
    let mut depth = 0;
    let mut i = open;
    while i < c.len() {
        match c[i] {
            '\\' => i += 1,
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn close_paren(c: &[char], open: usize) -> Option<usize> {
    let mut depth = 0;
    let mut i = open;
    while i < c.len() {
        match c[i] {
            '\\' => i += 1,
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn link(c: &[char], open: usize) -> Option<((usize, usize), usize)> {
    let close = close_bracket(c, open)?;
    let text = (open + 1, close);
    match c.get(close + 1) {
        Some('(') => Some((text, close_paren(c, close + 1)? + 1)),
        Some('[') => Some((text, close_bracket(c, close + 1)? + 1)),
        _ => None,
    }
}

fn tag_end(c: &[char], open: usize) -> Option<usize> {
    let first = *c.get(open + 1)?;
    if !(first.is_ascii_alphabetic() || first == '/') {
        return None;
    }
    let mut i = open + 1;
    while i < c.len() {
        match c[i] {
            '>' => return Some(i + 1),
            '<' => return None,
            _ => i += 1,
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wc(s: &str) -> (u32, u32) {
        let c = count(s);
        (c.words, c.chars)
    }

    #[test]
    fn shared_contract_table() {
        let raw = include_str!("../../../src-tauri/tests/fixtures/contract/counts.json");
        let table: serde_json::Value = serde_json::from_str(raw).unwrap();
        let cases = table["cases"].as_array().unwrap();
        assert!(cases.len() >= 19);
        for case in cases {
            let body = case["body"].as_str().unwrap();
            let want = (
                case["words"].as_u64().unwrap() as u32,
                case["chars"].as_u64().unwrap() as u32,
            );
            assert_eq!(
                wc(body),
                want,
                "{}: {body:?} → {:?}",
                case["name"],
                accepted_text(body)
            );
        }
    }

    #[test]
    fn markup_variants() {
        assert_eq!(accepted_text("## Bab ##\n"), "Bab\n");
        assert_eq!(accepted_text("#hashtag\n"), "#hashtag\n");
        assert_eq!(accepted_text("> - [x] done\n"), "done\n");
        assert_eq!(
            accepted_text("snake_case and _em_\n"),
            "snake_case and em\n"
        );
        assert_eq!(accepted_text("5 * 3 = 15\n"), "5 * 3 = 15\n");
        assert_eq!(
            accepted_text("a <b>bold</b> <https://x.y> c\n"),
            "a bold  c\n"
        );
        assert_eq!(accepted_text("[ref]: https://x.y\nText\n"), "Text\n");
        assert_eq!(accepted_text("[a [b] c](u(1)) [x][r]\n"), "a [b] c x\n");
        assert_eq!(accepted_text("``a `b` c``\n"), "a `b` c\n");
        assert_eq!(
            accepted_text("```js\nlet x = *y*;\n```\n"),
            "let x = *y*;\n"
        );
        assert_eq!(accepted_text("{--multi\nline--} kept\n"), " kept\n");
        assert_eq!(accepted_text("<!-- a\nb -->c\n"), "c\n");
        assert_eq!(accepted_text("{++ unclosed\n"), "{++ unclosed\n");
    }

    #[test]
    fn word_rules() {
        assert_eq!(wc("anak-anak").0, 1);
        assert_eq!(wc("— – …").0, 0);
        assert_eq!(wc("ラーメン屋").0, 5);
        assert_eq!(wc("abc漢字def").0, 4);
        assert_eq!(wc("e\u{301}t\u{e9}"), (1, 3), "grapheme clusters");
        assert_eq!(
            wc("a\x0Bb").1,
            2,
            "vertical tab is whitespace in ASCII fast path"
        );
    }
}
