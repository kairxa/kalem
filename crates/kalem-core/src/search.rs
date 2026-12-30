use std::sync::OnceLock;

use regex::{Regex, RegexBuilder};

use crate::model::{SearchHit, SearchQuery, TextScope};
use crate::{Error, Result};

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
    pub ruby_boundary_unsafe: bool,
    pub ruby_base_range: Option<std::ops::Range<usize>>,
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
        if field == TextScope::Body {
            let proj = crate::furigana::project_base_only(text);
            if !proj.spans.is_empty() {
                return self.find_projected(text, &proj, field, replacement, limit);
            }
        }
        self.find_plain(text, field, replacement, limit)
    }

    fn find_plain(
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

    pub fn find_replace_limited(
        &self,
        text: &str,
        field: TextScope,
        replacement: &str,
        limit: usize,
    ) -> (Vec<Found>, bool, u32) {
        if field != TextScope::Body || !text.contains('{') || !text.contains('|') {
            let lim = if limit == usize::MAX {
                usize::MAX
            } else {
                limit.saturating_add(1)
            };
            let mut hits = self.find_plain(text, field, Some(replacement), lim);
            let truncated = hits.len() > limit;
            if truncated {
                hits.truncate(limit);
            }
            return (hits, truncated, 0);
        }
        let proj = crate::furigana::project_base_only(text);
        if proj.spans.is_empty() {
            let lim = if limit == usize::MAX {
                usize::MAX
            } else {
                limit.saturating_add(1)
            };
            let mut hits = self.find_plain(text, field, Some(replacement), lim);
            let truncated = hits.len() > limit;
            if truncated {
                hits.truncate(limit);
            }
            return (hits, truncated, 0);
        }
        self.find_projected_replace_limited(text, &proj, field, replacement, limit)
    }

    fn find_projected_replace_limited(
        &self,
        orig: &str,
        proj: &crate::furigana::BaseProjection,
        field: TextScope,
        replacement: &str,
        limit: usize,
    ) -> (Vec<Found>, bool, u32) {
        let mut out = Vec::new();
        let mut pending: Vec<Found> = Vec::new();
        let mut pending_base: Option<std::ops::Range<usize>> = None;
        let mut pos = Pos::default();
        let mut skipped = 0u32;
        let mut truncated = false;

        let flush_pending = |pending: &mut Vec<Found>,
                             pending_base: &mut Option<std::ops::Range<usize>>,
                             out: &mut Vec<Found>,
                             skipped: &mut u32,
                             truncated: &mut bool| {
            let Some(base_range) = pending_base.take() else {
                pending.clear();
                return;
            };
            if pending.is_empty() {
                return;
            }
            let mut combined = String::new();
            let mut cur = base_range.start;
            for h in pending.iter() {
                if h.bytes.start >= cur && h.bytes.end <= base_range.end {
                    combined.push_str(&orig[cur..h.bytes.start]);
                    combined.push_str(h.hit.replacement.as_deref().unwrap_or_default());
                    cur = h.bytes.end;
                }
            }
            combined.push_str(&orig[cur..base_range.end]);
            if crate::furigana::is_valid_ruby_base(&combined) {
                for h in pending.drain(..) {
                    if out.len() >= limit {
                        *truncated = true;
                        break;
                    }
                    out.push(h);
                }
                pending.clear();
            } else {
                *skipped = skipped.saturating_add(pending.len() as u32);
                pending.clear();
            }
        };

        let mut push_one = |m: regex::Match<'_>, repl: String| -> bool {
            let mut tmp = Vec::with_capacity(1);
            push_projected_hit(orig, proj, field, m, Some(repl), &mut pos, &mut tmp);
            let Some(hit) = tmp.pop() else {
                return false;
            };
            if hit.ruby_boundary_unsafe {
                if hit.ruby_base_range.is_none() || hit.ruby_base_range != pending_base {
                    flush_pending(
                        &mut pending,
                        &mut pending_base,
                        &mut out,
                        &mut skipped,
                        &mut truncated,
                    );
                    if truncated {
                        return true;
                    }
                }
                skipped = skipped.saturating_add(1);
                return false;
            }
            match hit.ruby_base_range.clone() {
                Some(br) => {
                    if pending_base.as_ref() != Some(&br) {
                        flush_pending(
                            &mut pending,
                            &mut pending_base,
                            &mut out,
                            &mut skipped,
                            &mut truncated,
                        );
                        if truncated {
                            return true;
                        }
                        pending_base = Some(br);
                    }
                    pending.push(hit);
                    false
                }
                None => {
                    flush_pending(
                        &mut pending,
                        &mut pending_base,
                        &mut out,
                        &mut skipped,
                        &mut truncated,
                    );
                    if truncated {
                        return true;
                    }
                    if out.len() >= limit {
                        truncated = true;
                        return true;
                    }
                    out.push(hit);
                    false
                }
            }
        };

        if self.regex {
            for caps in self.re.captures_iter(&proj.text) {
                let m = caps.get(0).expect("group 0 always matches");
                if m.is_empty()
                    || (self.whole_word && !word_bounded(&proj.text, m.start(), m.end()))
                {
                    continue;
                }
                let mut dst = String::new();
                caps.expand(replacement, &mut dst);
                if push_one(m, dst) {
                    break;
                }
            }
        } else {
            for m in self.re.find_iter(&proj.text) {
                if m.is_empty()
                    || (self.whole_word && !word_bounded(&proj.text, m.start(), m.end()))
                {
                    continue;
                }
                if push_one(m, replacement.to_string()) {
                    break;
                }
            }
        }
        if !truncated {
            flush_pending(
                &mut pending,
                &mut pending_base,
                &mut out,
                &mut skipped,
                &mut truncated,
            );
        }
        (out, truncated, skipped)
    }

    fn find_projected(
        &self,
        orig: &str,
        proj: &crate::furigana::BaseProjection,
        field: TextScope,
        replacement: Option<&str>,
        limit: usize,
    ) -> Vec<Found> {
        let mut out = Vec::new();
        let mut pos = Pos::default();
        let mut safe_count = 0usize;
        if self.regex
            && let Some(repl) = replacement
        {
            for caps in self.re.captures_iter(&proj.text) {
                if safe_count >= limit {
                    break;
                }
                let m = caps.get(0).expect("group 0 always matches");
                if m.is_empty()
                    || (self.whole_word && !word_bounded(&proj.text, m.start(), m.end()))
                {
                    continue;
                }
                let mut dst = String::new();
                caps.expand(repl, &mut dst);
                if push_projected_hit(orig, proj, field, m, Some(dst), &mut pos, &mut out) {
                    safe_count += 1;
                }
            }
        } else {
            for m in self.re.find_iter(&proj.text) {
                if safe_count >= limit {
                    break;
                }
                if m.is_empty()
                    || (self.whole_word && !word_bounded(&proj.text, m.start(), m.end()))
                {
                    continue;
                }
                if push_projected_hit(
                    orig,
                    proj,
                    field,
                    m,
                    replacement.map(str::to_string),
                    &mut pos,
                    &mut out,
                ) {
                    safe_count += 1;
                }
            }
        }
        out
    }
}

pub fn filter_ruby_replace_groups(orig: &str, hits: Vec<Found>) -> (Vec<Found>, u32) {
    let mut kept = Vec::with_capacity(hits.len());
    let mut skipped = 0u32;
    let mut i = 0usize;
    while i < hits.len() {
        let Some(base_range) = hits[i].ruby_base_range.clone() else {
            if hits[i].ruby_boundary_unsafe {
                skipped = skipped.saturating_add(1);
            } else {
                kept.push(hits[i].clone());
            }
            i += 1;
            continue;
        };
        let mut j = i + 1;
        while j < hits.len() && hits[j].ruby_base_range.as_ref() == Some(&base_range) {
            j += 1;
        }
        let mut safe_group = Vec::with_capacity(j - i);
        for h in &hits[i..j] {
            if h.ruby_boundary_unsafe {
                skipped = skipped.saturating_add(1);
            } else {
                safe_group.push(h.clone());
            }
        }
        if !safe_group.is_empty() {
            let mut combined = String::new();
            let mut cur = base_range.start;
            for h in &safe_group {
                if h.bytes.start >= cur && h.bytes.end <= base_range.end {
                    combined.push_str(&orig[cur..h.bytes.start]);
                    combined.push_str(h.hit.replacement.as_deref().unwrap_or_default());
                    cur = h.bytes.end;
                }
            }
            combined.push_str(&orig[cur..base_range.end]);
            if crate::furigana::is_valid_ruby_base(&combined) {
                kept.extend(safe_group);
            } else {
                skipped = skipped.saturating_add(safe_group.len() as u32);
            }
        }
        i = j;
    }
    (kept, skipped)
}

fn push_projected_hit(
    orig: &str,
    proj: &crate::furigana::BaseProjection,
    field: TextScope,
    m: regex::Match<'_>,
    replacement: Option<String>,
    pos: &mut Pos,
    out: &mut Vec<Found>,
) -> bool {
    let Some(orig_range) = proj.orig_range(m.start(), m.end()) else {
        return false;
    };
    let crosses = proj.crosses_ruby_boundary(m.start(), m.end());
    let mut unsafe_replace = crosses;
    let ruby_base_range = if !crosses {
        proj.span_of_proj_byte[m.start()].map(|idx| proj.spans[idx].base.clone())
    } else {
        None
    };
    if !unsafe_replace
        && let Some(repl) = replacement.as_deref()
        && let Some(base) = &ruby_base_range
    {
        let mut candidate = String::with_capacity(base.len() + repl.len());
        candidate.push_str(&orig[base.start..orig_range.start]);
        candidate.push_str(repl);
        candidate.push_str(&orig[orig_range.end..base.end]);
        if !crate::furigana::is_valid_ruby_base(&candidate) {
            unsafe_replace = true;
        }
    }
    let start = pos.advance(orig, orig_range.start);
    let line = pos.line;
    let end = pos.advance(orig, orig_range.end);
    let counts_as_safe = replacement.is_none() || !unsafe_replace;
    out.push(Found {
        bytes: orig_range,
        ruby_boundary_unsafe: unsafe_replace,
        ruby_base_range,
        hit: SearchHit {
            field,
            start,
            end,
            line,
            before: before(&proj.text, m.start()),
            text: m.as_str().to_string(),
            after: after(&proj.text, m.end()),
            replacement,
        },
    });
    counts_as_safe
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
        ruby_boundary_unsafe: false,
        ruby_base_range: None,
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
    use crate::model::SearchScope;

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
