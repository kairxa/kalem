use serde::Deserialize;

use crate::core::codex::matcher::{Matcher, Source, patterns};
use crate::core::model::{Alias, CodexPattern};

#[derive(Deserialize)]
struct Entry {
    id: String,
    title: String,
    aliases: Vec<Alias>,
    #[serde(default = "linked")]
    link: bool,
}

fn linked() -> bool {
    true
}

#[derive(Deserialize)]
struct Fixture {
    entries: Vec<Entry>,
    patterns: Vec<CodexPattern>,
    cases: Vec<Case>,
    critic: Vec<Case>,
    unlinked: Unlinked,
}

#[derive(Deserialize)]
struct Unlinked {
    entries: Vec<Entry>,
    patterns: Vec<CodexPattern>,
    cases: Vec<Case>,
}

#[derive(Deserialize)]
struct Case {
    name: String,
    text: String,
    expect: Vec<Expect>,
}

#[derive(Deserialize, Debug, PartialEq)]
struct Expect {
    start: u32,
    end: u32,
    entry: String,
    text: String,
}

fn fixture() -> Fixture {
    let raw = include_str!("../../../tests/fixtures/contract/mentions.json");
    serde_json::from_str(raw).unwrap()
}

fn sources(entries: &[Entry]) -> impl Iterator<Item = Source<'_>> {
    entries.iter().map(|e| Source {
        id: &e.id,
        title: &e.title,
        aliases: &e.aliases,
        link: e.link,
    })
}

fn slice16(text: &str, start: u32, end: u32) -> String {
    let units: Vec<u16> = text.encode_utf16().collect();
    String::from_utf16(&units[start as usize..end as usize]).unwrap()
}

#[test]
fn patterns_are_exactly_the_fixture() {
    let f = fixture();
    assert_eq!(patterns(sources(&f.entries)), f.patterns);
    let mut reversed = f.entries;
    reversed.reverse();
    assert_eq!(
        patterns(sources(&reversed)),
        f.patterns,
        "independent of entry order"
    );
}

#[test]
fn every_case_finds_exactly_its_mentions() {
    let f = fixture();
    let m = Matcher::new(f.patterns.clone());
    for c in &f.cases {
        let got: Vec<Expect> = m
            .find_utf16(&c.text)
            .into_iter()
            .map(|(s, e, i)| Expect {
                start: s,
                end: e,
                entry: m.patterns[i].entry_id.clone(),
                text: slice16(&c.text, s, e),
            })
            .collect();
        assert_eq!(got, c.expect, "{}", c.name);
    }
}

#[test]
fn line_by_line_equals_the_whole_text() {
    let f = fixture();
    let m = Matcher::new(f.patterns.clone());
    for c in &f.cases {
        let whole = m.find_utf16(&c.text);
        let mut at = 0u32;
        let mut per_line = Vec::new();
        for line in c.text.split('\n') {
            per_line.extend(
                m.find_utf16(line)
                    .into_iter()
                    .map(|(s, e, i)| (s + at, e + at, i)),
            );
            at += line.encode_utf16().count() as u32 + 1;
        }
        assert_eq!(per_line, whole, "{}", c.name);
    }
}

#[test]
fn critic_cases_skip_comments_deletions_and_old_sides() {
    let f = fixture();
    assert!(f.critic.len() >= 8);
    let m = Matcher::new(f.patterns.clone());
    for c in &f.critic {
        let masked = crate::core::critic::mask(&c.text);
        let got: Vec<Expect> = m
            .find_utf16(&masked)
            .into_iter()
            .map(|(s, e, i)| Expect {
                start: s,
                end: e,
                entry: m.patterns[i].entry_id.clone(),
                text: slice16(&c.text, s, e),
            })
            .collect();
        assert_eq!(got, c.expect, "{}", c.name);
    }
}

#[test]
fn unlinked_entries_make_no_pattern() {
    let f = fixture().unlinked;
    assert!(f.entries.iter().any(|e| !e.link));
    let pats = patterns(sources(&f.entries));
    assert_eq!(pats, f.patterns);
    let m = Matcher::new(pats);
    for c in &f.cases {
        let got: Vec<Expect> = m
            .find_utf16(&c.text)
            .into_iter()
            .map(|(s, e, i)| Expect {
                start: s,
                end: e,
                entry: m.patterns[i].entry_id.clone(),
                text: slice16(&c.text, s, e),
            })
            .collect();
        assert_eq!(got, c.expect, "{}", c.name);
    }
}
