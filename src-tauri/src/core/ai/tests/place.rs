use serde_json::Value;

use super::contract;
use crate::core::ai::model::{AiPlaceItem, AiPlaceOutcome, AiRange};
use crate::core::ai::place::{self, place, place_in, place_with_spans_in, unmark, unplace};
use crate::core::critic::{self, CriticKind};

fn items_of(v: &Value) -> Vec<AiPlaceItem> {
    serde_json::from_value(v.clone()).unwrap()
}

fn kinds(body: &str) -> Vec<(CriticKind, String)> {
    critic::spans(body)
        .into_iter()
        .map(|s| (s.kind, body[s.from..s.to].to_string()))
        .collect()
}

fn check(body: &str, items: &[AiPlaceItem], name: &str) {
    check_in(body, items, None, name)
}

fn check_in(body: &str, items: &[AiPlaceItem], range: Option<&AiRange>, name: &str) {
    let (out, outcomes, written) = place_with_spans_in(body, items, range);
    assert_eq!(outcomes.len(), items.len(), "{name}");
    let placed = outcomes
        .iter()
        .filter(|o| **o == AiPlaceOutcome::Placed)
        .count();
    if placed == 0 {
        assert_eq!(out, body, "{name}: nothing placed, same bytes");
        assert!(written.is_empty());
        return;
    }
    assert_eq!(
        unplace(&out, &written),
        body,
        "{name}: removing the placed spans"
    );
    let old: Vec<(CriticKind, String)> = critic::spans(&out)
        .into_iter()
        .filter(|s| {
            !written
                .iter()
                .any(|(_, r)| r.start == s.from && r.end == s.to)
        })
        .map(|s| (s.kind, out[s.from..s.to].to_string()))
        .collect();
    assert_eq!(old, kinds(body), "{name}: the old spans stay");
    assert_eq!(
        critic::spans(&out).len(),
        kinds(body).len() + written.len(),
        "{name}"
    );
    let comments = written
        .iter()
        .filter(|(k, _)| *k == CriticKind::Comment)
        .count();
    assert_eq!(
        comments, placed,
        "{name}: one marked comment per placed item"
    );
    if !body.contains(place::MARK) && items.iter().all(|i| matches!(i, AiPlaceItem::Note { .. })) {
        assert_eq!(unmark(&out).0, body, "{name}: unmark gives the original");
    }
}

#[test]
fn contract_place_cases() {
    let table = contract();
    let cases = table["place"].as_array().unwrap();
    assert!(cases.len() >= 30);
    let mut seen = std::collections::HashSet::new();
    for c in cases {
        let name = c["name"].as_str().unwrap();
        let body = c["body"].as_str().unwrap();
        let items = items_of(&c["items"]);
        let range: Option<AiRange> = serde_json::from_value(c["range"].clone()).unwrap();
        let (out, outcomes) = place_in(body, &items, range.as_ref());
        let want: Vec<AiPlaceOutcome> =
            serde_json::from_value(c["expect"]["outcomes"].clone()).unwrap();
        assert_eq!(outcomes, want, "{name}");
        assert_eq!(out, c["expect"]["body"].as_str().unwrap(), "{name}");
        check_in(body, &items, range.as_ref(), name);
        seen.extend(outcomes);
    }
    for o in [
        AiPlaceOutcome::Placed,
        AiPlaceOutcome::Stale,
        AiPlaceOutcome::Ambiguous,
        AiPlaceOutcome::InsideMarkup,
        AiPlaceOutcome::Overlap,
        AiPlaceOutcome::UnsafeText,
    ] {
        assert!(seen.contains(&o), "{o:?}");
    }
}

fn words(md: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for c in md.chars() {
        if c.is_alphabetic() {
            cur.push(c);
        } else {
            if cur.chars().count() >= 3 {
                out.push(std::mem::take(&mut cur));
            }
            cur.clear();
        }
    }
    if cur.chars().count() >= 3 {
        out.push(cur);
    }
    out
}

#[test]
fn every_corpus_body_round_trips() {
    let text = std::fs::read_to_string(super::fixture("dialect/corpus.json")).unwrap();
    let corpus: Value = serde_json::from_str(&text).unwrap();
    let mut placed = 0;
    for case in corpus["cases"].as_array().unwrap() {
        let md = case["md"].as_str().unwrap();
        let name = case["name"].as_str().unwrap();
        let w = words(md);
        let notes: Vec<AiPlaceItem> = w
            .iter()
            .map(|x| AiPlaceItem::Note {
                anchor: Some(x.clone()),
                text: format!("about {x} <<}} too"),
                at: None,
            })
            .collect();
        check(md, &notes, name);
        let edits: Vec<AiPlaceItem> = w
            .iter()
            .map(|x| AiPlaceItem::Edit {
                old: x.clone(),
                new: x.to_uppercase(),
                why: "w".into(),
            })
            .collect();
        check(md, &edits, name);
        let mut mix = Vec::new();
        for (i, x) in w.iter().enumerate() {
            mix.push(if i % 2 == 0 {
                notes[i].clone()
            } else {
                edits[i].clone()
            });
            let _ = x;
        }
        for at in [0u32, 3, 7, u32::MAX] {
            mix.push(AiPlaceItem::Note {
                anchor: None,
                text: "point".into(),
                at: Some(at),
            });
        }
        check(md, &mix, name);
        placed += place(md, &mix)
            .1
            .iter()
            .filter(|o| **o == AiPlaceOutcome::Placed)
            .count();
    }
    assert!(placed > 100, "the corpus placed {placed} items");
}

#[test]
fn comments_are_never_sent() {
    let body = "a {==b==}{>>note<<} c <!-- html\n\nkept? --> d {>>x<<}e {++f++}\n";
    assert_eq!(place::without_comments(body), "a {==b==} c  d e {++f++}\n");
    let start = body.find("note").unwrap();
    let end = body.find(" d").unwrap();
    assert_eq!(place::without_comments_in(body, start..end), " c ");
    assert_eq!(place::without_comments("plain\n"), "plain\n");
}
