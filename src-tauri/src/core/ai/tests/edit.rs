use serde_json::json;

use super::kit::*;
use crate::core::ai::model::*;
use crate::core::ai::place;
use crate::core::ai::tasks;
use crate::core::critic::{self, CriticKind};

fn pairs(reply: &str, body: &str) -> (Vec<(String, String)>, u32) {
    let p = tasks::edit_items(reply, body).expect("a readable reply");
    let v = p
        .items
        .iter()
        .map(|i| match i {
            AiPlaceItem::Edit { old, new, .. } => (old.clone(), new.clone()),
            other => panic!("{other:?}"),
        })
        .collect();
    (v, p.unreadable)
}

#[test]
fn the_rules_drop_what_isnt_a_small_edit() {
    let body = "Hujan turun di Gambir. Mara memeriksa ponselnya lagi dan lagi.\n";
    let reply = json!([
        {"old": "", "new": "Lalu kereta datang.", "why": "continue"},
        {"old": " ", "new": "x", "why": "blank"},
        {"old": "turun", "new": "a b c d e f g h i j k l m n o p q r s t u v w", "why": "long"},
        {"old": "turun", "new": "{++reda++}", "why": "markup"},
        {"old": "di Gambir", "new": "di stasiun~>Gambir", "why": "arrow"},
        {"old": "Gambir", "new": "Kota\nGambir", "why": "line break"},
        {"old": "Mara memeriksa", "new": "Mara melihat", "why": "ok"},
        {"old": "memeriksa ponselnya", "new": "menatap ponselnya", "why": "overlap"},
        {"old": "lagi dan lagi", "new": "berulang kali", "why": "ok"}
    ])
    .to_string();
    let (kept, dropped) = pairs(&reply, body);
    assert_eq!(
        kept,
        [
            ("Mara memeriksa".to_string(), "Mara melihat".to_string()),
            ("lagi dan lagi".to_string(), "berulang kali".to_string())
        ]
    );
    assert_eq!(dropped, 7);
    let (kept, _) = pairs(
        &json!([{"old": "turun", "new": "a b c d e f g h i j k l m n o p q r s t u v", "why": "w"}])
            .to_string(),
        body,
    );
    assert_eq!(kept.len(), 1);
}

#[test]
fn at_most_twelve_and_the_result_reparses() {
    let words: Vec<String> = (0..15).map(|i| format!("w{i:02}")).collect();
    let body = format!("{}.\n", words.join(" "));
    let reply = serde_json::Value::Array(
        words
            .iter()
            .map(|w| json!({"old": w, "new": w.to_uppercase(), "why": "caps"}))
            .collect(),
    )
    .to_string();
    let p = tasks::edit_items(&reply, &body).unwrap();
    assert_eq!(p.items.len(), 12);
    let (out, outcomes) = place::place(&body, &p.items);
    assert!(outcomes.iter().all(|o| *o == AiPlaceOutcome::Placed));
    let spans = critic::spans(&out);
    assert_eq!(spans.len(), 24);
    for pair in spans.chunks(2) {
        assert_eq!(pair[0].kind, CriticKind::Substitute);
        assert_eq!(pair[1].kind, CriticKind::Comment);
        assert_eq!(pair[0].to, pair[1].from, "the follower is directly after");
        assert!(place::is_marked(&out, &pair[1]));
    }
}

#[test]
fn an_edit_run() {
    let k = Kit::new();
    let o = Kit::ollama();
    k.replies(&[r#"[{"old":"","new":"Next.","why":"w"},{"old":"presque vide","new":"vide","why":"Shorter."}]"#]);
    let a = k.run(&o, &edit(CAFE));
    assert_eq!(a.state, AiTaskState::Done);
    assert_eq!(a.unreadable, 1);
    let Some(AiTaskResult::Edits {
        doc,
        base_hash,
        items,
    }) = a.result
    else {
        panic!()
    };
    assert_eq!(doc, CAFE);
    assert_eq!(base_hash, k.p.doc_read(CAFE).unwrap().hash);
    assert_eq!(items.len(), 1);
}
