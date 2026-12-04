use serde_json::{Value, json};

use super::contract;
use crate::core::ai::book::{Book, Entry};
use crate::core::ai::model::{AiCodexCandidate, AiPlaceItem};
use crate::core::ai::reply;
use crate::core::ai::tasks;

fn entries(v: Option<&Value>) -> Vec<Entry> {
    v.and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|e| Entry {
            id: e["id"].as_str().unwrap().into(),
            kind: serde_json::from_value(e["kind"].clone()).unwrap(),
            custom_kind: None,
            title: e["title"].as_str().unwrap().into(),
            aliases: serde_json::from_value(e["aliases"].clone()).unwrap(),
            disabled: Vec::new(),
            summary: None,
            body: String::new(),
            fields: Vec::new(),
            link: true,
        })
        .collect()
}

pub fn parse_case(c: &Value) -> Value {
    let kind = c["kind"].as_str().unwrap();
    let text = c["text"].as_str().unwrap();
    let cx = c.get("context").cloned().unwrap_or(json!({}));
    let book = Book {
        entries: entries(cx.get("entries")),
        ..Default::default()
    };
    let bad = json!({"failure": "bad_response"});
    let items = |p: Option<tasks::Parsed>| match p {
        Some(p) => json!({"items": p.items, "unreadable": p.unreadable}),
        None => bad.clone(),
    };
    match kind {
        "continuity" => items(tasks::continuity_items(text, &book)),
        "feedback" => items(tasks::feedback_items(
            text,
            cx["at"].as_u64().map(|n| n as u32),
        )),
        "edit" => items(tasks::edit_items(text, cx["body"].as_str().unwrap())),
        "synopsis" => reply::synopsis(text).map_or(bad, |t| json!({"text": t})),
        "ask" => reply::plain(text).map_or(bad, |t| json!({"text": t})),
        "codex" => {
            let cands: Vec<AiCodexCandidate> =
                serde_json::from_value(cx["candidates"].clone()).unwrap();
            match tasks::codex_ideas(text, &book, &cands) {
                Some((ideas, n)) => json!({"ideas": ideas, "unreadable": n}),
                None => bad,
            }
        }
        other => panic!("unknown kind {other}"),
    }
}

#[test]
fn contract_reply_cases() {
    let table = contract();
    let cases = table["replies"].as_array().unwrap();
    assert!(cases.len() >= 25);
    for c in cases {
        assert_eq!(parse_case(c), c["expect"], "{}", c["name"]);
    }
}

#[test]
fn salvage_respects_strings() {
    let t = r#"[{"quote": "a } b { c", "note": "x \" }"}, {"quote": "d", "no"#;
    let got = reply::objects(t).unwrap();
    assert_eq!(got.len(), 1);
    assert_eq!(got[0]["quote"], "a } b { c");
    assert!(reply::objects(r#"[{"quote": "a"#).is_none());
    assert!(reply::objects("no json here").is_none());
    assert_eq!(reply::objects("[]"), Some(Vec::new()));
}

#[test]
fn a_strict_parse_would_lose_truncated_replies() {
    let t = r#"[{"quote":"a","problem":"p1","entries":[]},{"quote":"b","pro"#;
    assert!(serde_json::from_str::<Value>(t).is_err());
    let got = tasks::continuity_items(t, &Book::default()).unwrap();
    assert_eq!(got.items.len(), 1);
    assert!(matches!(&got.items[0], AiPlaceItem::Note { anchor: Some(a), .. } if a == "a"));
}
