use std::sync::OnceLock;

use regex::{Regex, RegexBuilder};

use crate::core::model::{SearchHit, SearchQuery, TextScope};
use crate::core::{Error, Result};

pub const MAX_HITS: usize = 1000;
const CONTEXT: usize = 40;

pub fn regex_check(pattern: &str) -> Option<String> {
    Regex::new(pattern).err().map(|e| e.to_string())
}

pub struct Matcher {
    re: Regex,
    whole_word: bool,
    regex: bool,
}

#[derive(Debug, Clone)]
pub struct Found {
    pub bytes: std::ops::Range<usize>,
    pub hit: SearchHit,
}

impl Matcher {
    pub fn new(q: &SearchQuery) -> Result<Option<Matcher>> {
        if q.text.is_empty() {
            return Ok(None);
        }
        let pattern = if q.regex {
            q.text.clone()
        } else {
            regex::escape(&q.text)
        };
        let re = RegexBuilder::new(&pattern)
            .case_insensitive(!q.case)
            .build()
            .map_err(|e| Error::Invalid(e.to_string()))?;
        Ok(Some(Matcher {
            re,
            whole_word: q.whole_word,
            regex: q.regex,
        }))
    }

    pub fn find(
        &self,
        text: &str,
        field: TextScope,
        replacement: Option<&str>,
        limit: usize,
    ) -> Vec<Found> {
        let mut out = Vec::new();
        let mut pos = Pos::default();
        if self.regex
            && let Some(repl) = replacement
        {
            for caps in self.re.captures_iter(text) {
                if out.len() >= limit {
                    break;
                }
                let m = caps.get(0).expect("group 0 always matches");
                if m.is_empty() || (self.whole_word && !word_bounded(text, m.start(), m.end())) {
                    continue;
                }
                let mut dst = String::new();
                caps.expand(repl, &mut dst);
                push_hit(text, field, m, Some(dst), &mut pos, &mut out);
            }
        } else {
            for m in self.re.find_iter(text) {
                if out.len() >= limit {
                    break;
                }
                if m.is_empty() || (self.whole_word && !word_bounded(text, m.start(), m.end())) {
                    continue;
                }
                push_hit(
                    text,
                    field,
                    m,
                    replacement.map(str::to_string),
                    &mut pos,
                    &mut out,
                );
            }
        }
        out
    }
}

fn push_hit(
    text: &str,
    field: TextScope,
    m: regex::Match<'_>,
    replacement: Option<String>,
    pos: &mut Pos,
    out: &mut Vec<Found>,
) {
    let start = pos.advance(text, m.start());
    let line = pos.line;
    let end = pos.advance(text, m.end());
    out.push(Found {
        bytes: m.range(),
        hit: SearchHit {
            field,
            start,
            end,
            line,
            before: before(text, m.start()),
            text: m.as_str().to_string(),
            after: after(text, m.end()),
            replacement,
        },
    });
}

#[derive(Debug)]
struct Pos {
    byte: usize,
    utf16: u32,
    line: u32,
}

impl Default for Pos {
    fn default() -> Self {
        Pos {
            byte: 0,
            utf16: 0,
            line: 1,
        }
    }
}

impl Pos {
    fn advance(&mut self, text: &str, to: usize) -> u32 {
        let part = &text[self.byte..to];
        self.utf16 += if part.is_ascii() {
            part.len() as u32
        } else {
            part.encode_utf16().count() as u32
        };
        self.line += part.bytes().filter(|&b| b == b'\n').count() as u32;
        self.byte = to;
        self.utf16
    }
}

pub fn is_word_char(c: char) -> bool {
    if c.is_ascii() {
        return c.is_ascii_alphanumeric();
    }
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"^[\p{L}\p{N}]$").expect("valid class"));
    re.is_match(c.encode_utf8(&mut [0; 4]))
}

fn word_bounded(text: &str, start: usize, end: usize) -> bool {
    let before = text[..start].chars().next_back();
    let after = text[end..].chars().next();
    !before.is_some_and(is_word_char) && !after.is_some_and(is_word_char)
}

fn before(text: &str, at: usize) -> String {
    let line_start = text[..at].rfind('\n').map_or(0, |i| i + 1);
    let part = &text[line_start..at];
    let start = part
        .char_indices()
        .rev()
        .nth(CONTEXT - 1)
        .map_or(0, |(i, _)| i);
    part[start..].to_string()
}

fn after(text: &str, at: usize) -> String {
    let rest = &text[at..];
    let line = match rest.find('\n') {
        Some(i) => rest[..i].strip_suffix('\r').unwrap_or(&rest[..i]),
        None => rest,
    };
    line.chars().take(CONTEXT).collect()
}

pub fn apply(text: &str, edits: &[(std::ops::Range<usize>, String)]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for (range, with) in edits {
        out.push_str(&text[last..range.start]);
        out.push_str(with);
        last = range.end;
    }
    out.push_str(&text[last..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::model::SearchScope;

    fn q(text: &str, regex: bool, case: bool, whole_word: bool) -> SearchQuery {
        SearchQuery {
            text: text.into(),
            regex,
            case,
            whole_word,
            fields: vec![],
            scope: SearchScope::Manuscript,
        }
    }

    #[test]
    fn regex_check_accepts_rust_syntax_only() {
        assert_eq!(regex_check(r"(?i)kai\s+\w+"), None);
        assert_eq!(regex_check(r"(?P<n>x)\s+(?<m>y)"), None);
        assert!(regex_check("(").is_some());
        assert!(regex_check(r"(?<=a)b").is_some(), "no lookbehind");
        assert!(regex_check(r"(a)\1").is_some(), "no backreferences");
    }

    #[test]
    fn utf16_offsets_lines_and_context() {
        let m = Matcher::new(&q("x", false, false, false)).unwrap().unwrap();
        let hits = m.find("👋 a\r\nb x c\r\n", TextScope::Body, None, 10);
        assert_eq!(hits.len(), 1);
        let h = &hits[0].hit;
        assert_eq!((h.start, h.end, h.line), (8, 9, 2));
        assert_eq!((h.before.as_str(), h.after.as_str()), ("b ", " c"));
    }

    #[test]
    fn plain_text_is_escaped_and_whole_word_checks_letters() {
        let m = Matcher::new(&q("a.b", false, false, true))
            .unwrap()
            .unwrap();
        let hits = m.find("a.b axb xa.b a.b", TextScope::Body, None, 10);
        let starts: Vec<u32> = hits.iter().map(|f| f.hit.start).collect();
        assert_eq!(starts, [0, 13]);
    }

    #[test]
    fn context_is_capped_at_40_chars() {
        let text = format!("{}X{}", "a".repeat(50), "b".repeat(50));
        let m = Matcher::new(&q("X", false, true, false)).unwrap().unwrap();
        let h = &m.find(&text, TextScope::Body, None, 10)[0].hit;
        assert_eq!(h.before, "a".repeat(40));
        assert_eq!(h.after, "b".repeat(40));
    }

    #[test]
    fn limit_and_apply() {
        let m = Matcher::new(&q("a", false, false, false)).unwrap().unwrap();
        let hits = m.find("aaaa", TextScope::Body, Some("bc"), 3);
        assert_eq!(hits.len(), 3);
        let edits: Vec<_> = hits
            .iter()
            .map(|f| (f.bytes.clone(), f.hit.replacement.clone().unwrap()))
            .collect();
        assert_eq!(apply("aaaa", &edits), "bcbcbca");
    }
}
