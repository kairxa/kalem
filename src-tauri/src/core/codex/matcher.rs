use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::OnceLock;

use aho_corasick::{AhoCorasick, AhoCorasickBuilder, MatchKind};
use regex::Regex;
use unicode_normalization::UnicodeNormalization;

use crate::core::counts::is_cjk;
use crate::core::model::{Alias, AliasCase, CodexPattern};
use crate::core::search::is_word_char;

pub struct Source<'a> {
    pub id: &'a str,
    pub title: &'a str,
    pub aliases: &'a [Alias],
    pub link: bool,
}

fn is_js_space(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202f}'
                | '\u{205f}'
                | '\u{3000}'
                | '\u{feff}'
    )
}

pub fn clean_text(text: &str) -> String {
    let nfc: String = text.nfc().collect();
    let mut out = String::with_capacity(nfc.len());
    let mut space = false;
    for c in nfc.trim_matches(is_js_space).chars() {
        if is_js_space(c) {
            space = true;
            continue;
        }
        if space {
            out.push(' ');
            space = false;
        }
        out.push(c);
    }
    out
}

fn macron_free(c: char) -> Option<&'static str> {
    Some(match c {
        'ā' => "a",
        'ē' => "e",
        'ī' => "i",
        'ō' => "o",
        'ū' => "u",
        'Ā' => "A",
        'Ē' => "E",
        'Ī' => "I",
        'Ō' => "O",
        'Ū' => "U",
        _ => return None,
    })
}

fn macron_long(c: char) -> Option<&'static str> {
    Some(match c {
        'ā' => "aa",
        'ē' => "ee",
        'ī' => "ii",
        'ō' => "ou",
        'ū' => "uu",
        'Ā' => "Aa",
        'Ē' => "Ee",
        'Ī' => "Ii",
        'Ō' => "Ou",
        'Ū' => "Uu",
        _ => return None,
    })
}

pub fn variants(text: &str) -> Vec<String> {
    if !text.chars().any(|c| macron_free(c).is_some()) {
        return vec![text.to_string()];
    }
    let map = |f: fn(char) -> Option<&'static str>| {
        text.chars().fold(String::new(), |mut s, c| {
            match f(c) {
                Some(r) => s.push_str(r),
                None => s.push(c),
            }
            s
        })
    };
    vec![text.to_string(), map(macron_free), map(macron_long)]
}

fn case_rank(c: AliasCase) -> u8 {
    match c {
        AliasCase::Sensitive => 0,
        AliasCase::Auto => 1,
        AliasCase::Insensitive => 2,
    }
}

fn cmp_utf16(a: &str, b: &str) -> Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

pub fn compare_patterns(a: &CodexPattern, b: &CodexPattern) -> Ordering {
    utf16_len(&b.text)
        .cmp(&utf16_len(&a.text))
        .then(case_rank(a.case).cmp(&case_rank(b.case)))
        .then_with(|| cmp_utf16(&a.text, &b.text))
        .then_with(|| cmp_utf16(&a.entry_id, &b.entry_id))
}

pub fn patterns<'a>(entries: impl IntoIterator<Item = Source<'a>>) -> Vec<CodexPattern> {
    let mut best: HashMap<String, (u8, CodexPattern)> = HashMap::new();
    for e in entries.into_iter().filter(|e| e.link) {
        let title = std::iter::once((e.title, AliasCase::Auto, true));
        let aliases = e
            .aliases
            .iter()
            .filter(|a| !a.disabled)
            .map(|a| (a.text.as_str(), a.case, false));
        for (raw, case, is_title) in title.chain(aliases) {
            let text = clean_text(raw);
            if text.is_empty() {
                continue;
            }
            for (i, v) in variants(&text).into_iter().enumerate() {
                if v.chars().count() < 2 {
                    continue;
                }
                let source = match (is_title, i == 0) {
                    (true, true) => 0,
                    (false, true) => 1,
                    (true, false) => 2,
                    (false, false) => 3,
                };
                let cand = CodexPattern {
                    entry_id: e.id.to_string(),
                    text: v.clone(),
                    case,
                };
                let better = match best.get(&v) {
                    None => true,
                    Some((s, old)) => {
                        source < *s
                            || (source == *s
                                && (cmp_utf16(&cand.entry_id, &old.entry_id) == Ordering::Less
                                    || (cand.entry_id == old.entry_id
                                        && case_rank(cand.case) < case_rank(old.case))))
                    }
                };
                if better {
                    best.insert(v, (source, cand));
                }
            }
        }
    }
    let mut out: Vec<CodexPattern> = best.into_values().map(|(_, p)| p).collect();
    out.sort_by(compare_patterns);
    out
}

pub const ID_SUFFIXES: &[&str] = &["nya", "lah", "kah", "pun", "ku", "mu"];

fn is_upper(c: char) -> bool {
    if c.is_ascii() {
        return c.is_ascii_uppercase();
    }
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^\p{Lu}$").expect("valid class"))
        .is_match(c.encode_utf8(&mut [0; 4]))
}

fn is_latin(c: char) -> bool {
    if c.is_ascii() {
        return c.is_ascii_alphabetic();
    }
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^\p{Script=Latin}$").expect("valid class"))
        .is_match(c.encode_utf8(&mut [0; 4]))
}

fn needs_boundary(c: char) -> bool {
    is_word_char(c) && !is_cjk(c)
}

struct Rule {
    sensitive: bool,
    exact_first: Option<char>,
    left: bool,
    right: bool,
    suffix: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hit {
    pub start: usize,
    pub end: usize,
    pub pattern: usize,
}

pub struct Matcher {
    pub patterns: Vec<CodexPattern>,
    rules: Vec<Rule>,
    ac: Option<AhoCorasick>,
}

impl Matcher {
    pub fn new(patterns: Vec<CodexPattern>) -> Matcher {
        let rules = patterns
            .iter()
            .map(|p| {
                let first = p.text.chars().next().unwrap_or(' ');
                let last = p.text.chars().next_back().unwrap_or(' ');
                Rule {
                    sensitive: p.case == AliasCase::Sensitive,
                    exact_first: (p.case == AliasCase::Auto && is_upper(first)).then_some(first),
                    left: needs_boundary(first),
                    right: needs_boundary(last),
                    suffix: is_latin(last),
                }
            })
            .collect();
        let ac = (!patterns.is_empty()).then(|| {
            AhoCorasickBuilder::new()
                .ascii_case_insensitive(true)
                .match_kind(MatchKind::Standard)
                .build(patterns.iter().map(|p| p.text.as_str()))
                .expect("plain patterns always build")
        });
        Matcher {
            patterns,
            rules,
            ac,
        }
    }

    fn accepts(&self, text: &str, start: usize, end: usize, pattern: usize) -> bool {
        let rule = &self.rules[pattern];
        let found = &text[start..end];
        if rule.sensitive && found != self.patterns[pattern].text {
            return false;
        }
        if let Some(first) = rule.exact_first
            && !found.starts_with(first)
        {
            return false;
        }
        if rule.left && text[..start].chars().next_back().is_some_and(is_word_char) {
            return false;
        }
        if rule.right {
            let after = &text[end..];
            let free = |rest: &str| !rest.chars().next().is_some_and(is_word_char);
            let with_suffix = rule.suffix
                && ID_SUFFIXES.iter().any(|s| {
                    after
                        .get(..s.len())
                        .is_some_and(|head| head.eq_ignore_ascii_case(s))
                        && free(&after[s.len()..])
                });
            if !free(after) && !with_suffix {
                return false;
            }
        }
        true
    }

    pub fn find(&self, text: &str) -> Vec<Hit> {
        let Some(ac) = &self.ac else {
            return Vec::new();
        };
        let mut cands: Vec<Hit> = ac
            .find_overlapping_iter(text)
            .filter(|m| self.accepts(text, m.start(), m.end(), m.pattern().as_usize()))
            .map(|m| Hit {
                start: m.start(),
                end: m.end(),
                pattern: m.pattern().as_usize(),
            })
            .collect();
        if cands.len() <= 1 {
            return cands;
        }
        cands.sort_unstable_by_key(|h| (h.start, h.pattern));
        let mut write = 0;
        let mut pos = 0;
        for read in 0..cands.len() {
            let h = cands[read];
            if h.start >= pos {
                pos = h.end;
                cands[write] = h;
                write += 1;
            }
        }
        cands.truncate(write);
        cands
    }

    pub fn find_utf16(&self, text: &str) -> Vec<(u32, u32, usize)> {
        let hits = self.find(text);
        let mut conv = Utf16::default();
        hits.iter()
            .map(|h| {
                let s = conv.at(text, h.start);
                let e = conv.at(text, h.end);
                (s, e, h.pattern)
            })
            .collect()
    }
}

#[derive(Default)]
pub struct Utf16 {
    byte: usize,
    units: u32,
}

impl Utf16 {
    pub fn at(&mut self, text: &str, to: usize) -> u32 {
        if to < self.byte {
            *self = Utf16::default();
        }
        let slice = &text[self.byte..to];
        self.units += if slice.is_ascii() {
            slice.len() as u32
        } else {
            slice.encode_utf16().count() as u32
        };
        self.byte = to;
        self.units
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(entry: &str, text: &str, case: AliasCase) -> CodexPattern {
        CodexPattern {
            entry_id: entry.into(),
            text: text.into(),
            case,
        }
    }

    #[test]
    fn variants_follow_the_js_rules() {
        assert_eq!(
            variants("Ōno Kōhei"),
            vec!["Ōno Kōhei", "Ono Kohei", "Ouno Kouhei"]
        );
        assert_eq!(variants("Mara"), vec!["Mara"]);
    }

    #[test]
    fn cleaning_matches_js() {
        assert_eq!(clean_text("  Nenek \t\n Sumi\u{3000}"), "Nenek Sumi");
        assert_eq!(clean_text("\u{feff}Kai"), "Kai");
        assert_eq!(clean_text("Sato\u{304}"), "Satō");
    }

    #[test]
    fn utf16_order_not_code_point_order() {
        assert_eq!(cmp_utf16("\u{1F600}", "\u{FF21}"), Ordering::Less);
        assert_eq!("\u{1F600}".cmp("\u{FF21}"), Ordering::Greater);
    }

    #[test]
    fn enclitics_in_either_case_and_none_inside_a_word() {
        let m = Matcher::new(vec![p("b", "Budi", AliasCase::Auto)]);
        assert_eq!(m.find("BudiNYA").len(), 1);
        assert_eq!(m.find("Budinyax").len(), 0);
        assert_eq!(m.find("Budiman").len(), 0);
    }

    #[test]
    fn no_patterns_no_hits() {
        assert!(Matcher::new(Vec::new()).find("Mara").is_empty());
    }
}
