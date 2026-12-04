use std::collections::HashMap;
use std::time::Instant;

use serde_json::json;

use super::contract;
use super::kit::*;
use crate::core::ai::cite;
use crate::core::ai::context::{assemble, whole_book};
use crate::core::ai::model::*;
use crate::core::ai::tasks;
use crate::core::ai::tokens::tokens;
use crate::core::fs::StdFs;
use crate::core::model::{SearchQuery, SearchScope};

#[test]
fn contract_cite_cases() {
    let table = contract();
    let cases = table["cite"].as_array().unwrap();
    assert!(cases.len() >= 12);
    for c in cases {
        let keys: Vec<String> = serde_json::from_value(c["keys"].clone()).unwrap();
        let bodies: HashMap<String, String> = serde_json::from_value(c["bodies"].clone()).unwrap();
        let body_of = |id: &str| bodies.get(id).cloned();
        let (text, cites) = cite::resolve(c["answer"].as_str().unwrap(), &keys, &body_of);
        let got = json!({"text": text, "cites": cites});
        assert_eq!(got, c["expect"], "{}", c["name"]);
    }
}

fn hit(k: &Kit, doc: &str, quote: &str) -> (u32, u32) {
    let r =
        k.p.search(&SearchQuery {
            text: quote.into(),
            regex: false,
            case: true,
            whole_word: false,
            fields: Vec::new(),
            scope: SearchScope::Manuscript,
        })
        .unwrap();
    let d = r.docs.iter().find(|d| d.id == doc).unwrap();
    (d.hits[0].start, d.hits[0].end)
}

#[test]
fn questions_retrieve_and_cite_their_scene() {
    let k = Kit::new();
    k.memory(ROOFTOP, "Kai says goodbye before the festival.", &[], true);
    k.memory(STASIUN, "Mara waits for the last train.", &[], true);
    let b = k.book();
    let (fresh, _) = tasks::memories(&StdFs, &k.root, &b);
    let whole = tokens(&whole_book(&b));
    let cases = [
        (
            "Siapa yang memeriksa ponselnya?",
            STASIUN,
            "memeriksa ponselnya",
        ),
        (
            "Apa yang terjadi saat hujan di peron?",
            STASIUN,
            "Hujan mengguyur atap peron.",
        ),
        (
            "What did the city do below them?",
            ROOFTOP,
            "The city hummed below them.",
        ),
        ("Was the café empty?", CAFE, "Le café était presque vide."),
        (
            "When did the last train leave without her?",
            EKI,
            "The last train left",
        ),
        (
            "Who says goodbye before the festival?",
            ROOFTOP,
            "You came back",
        ),
    ];
    for (q, want, quote) in cases {
        let c = assemble(&b, &fresh, whole - 20, q);
        assert!(!c.whole, "{q}: retrieval");
        assert_eq!(c.scenes.first().map(String::as_str), Some(want), "{q}");
        let n = c.keys.iter().position(|id| id == want).unwrap() + 1;
        let body_of = |id: &str| b.scene(id).map(|s| s.body.clone());
        let (text, cites) = cite::resolve(
            &format!("It says so [S{n} \"{quote}\"]."),
            &c.keys,
            &body_of,
        );
        assert_eq!(text, "It says so [1].");
        assert_eq!(cites[0].doc, want, "{q}");
        assert!(cites[0].found, "{q}");
        assert_eq!((cites[0].start, cites[0].end), hit(&k, want, quote), "{q}");
    }
}

#[test]
fn an_ask_run() {
    let k = Kit::new();
    let o = Kit::ollama();
    k.replies(&[r#"Mara waits [S1 "Mara memeriksa ponselnya lagi."] [S99 "x"]; later [S2 "the city was loud"]."#]);
    let a = k.run(&o, &ask("Who waits?"));
    let Some(AiTaskResult::Answer { text, cites }) = a.result else {
        panic!("{a:?}")
    };
    assert_eq!(text, "Mara waits [1]; later [2].");
    assert_eq!(cites.len(), 2);
    assert_eq!((cites[0].doc.as_str(), cites[0].found), (STASIUN, true));
    assert_eq!(
        (cites[1].doc.as_str(), cites[1].found, cites[1].start),
        (ROOFTOP, false, 0)
    );
    let (_, shared, input, _) = sent(&k.chats()[0]);
    assert_eq!(input, "Question: Who waits?");
    let shared = shared.unwrap();
    assert!(shared.contains("## Scene S1: Stasiun Gambir (k7f3q2xd)"));
    assert!(!shared.contains("{>>"), "comments stripped");
}

#[test]
fn a_key_outside_the_context_is_dropped() {
    let k = Kit::new();
    let b = k.book();
    let body_of = |id: &str| b.scene(id).map(|s| s.body.clone());
    let keys = vec![ROOFTOP.to_string()];
    let (text, cites) = cite::resolve(
        r#"A [S1 "The city hummed"] B [S2 "Hujan mengguyur"]."#,
        &keys,
        &body_of,
    );
    assert_eq!(text, "A [1] B.");
    assert_eq!(cites.len(), 1);
    assert_eq!(cites[0].doc, ROOFTOP);
}

#[test]
#[ignore = "timing: scripts/check-m1.sh runs it alone (cargo test -- --ignored --test-threads=1)"]
fn series_assemble_budget() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("series");
    super::memory::series(&root);
    let p = crate::core::tests::open(&root);
    let book = crate::core::ai::book::from_project(&p, &StdFs).unwrap();
    let mems: HashMap<String, SceneMemory> = book
        .scenes
        .iter()
        .map(|s| {
            (
                s.id.clone(),
                SceneMemory {
                    v: 1,
                    id: s.id.clone(),
                    hash: String::new(),
                    provider: AiProviderId::Ollama,
                    model: "llama3.2".into(),
                    built: "2026-10-25T10:00:00+07:00".into(),
                    summary: format!("{} waits by the lighthouse; the ferry is late.", s.title),
                    who: Vec::new(),
                    place: Vec::new(),
                    when: None,
                    changes: vec!["The lantern goes out.".into()],
                    entries: Vec::new(),
                    tokens: AiTokens::default(),
                    shape: None,
                },
            )
        })
        .collect();
    let mut best = std::time::Duration::MAX;
    let mut c = None;
    for _ in 0..3 {
        let start = Instant::now();
        c = Some(assemble(
            &book,
            &mems,
            60_000,
            "lighthouse lantern ferry pelabuhan",
        ));
        best = best.min(start.elapsed());
    }
    let c = c.unwrap();
    println!(
        "M9b #18: assemble with {} memories {} ms ({} tokens, {} scenes whole)",
        mems.len(),
        best.as_millis(),
        c.tokens,
        c.scenes.len()
    );
    assert!(!c.whole && c.tokens <= 60_000);
    assert!(best.as_millis() <= 1_000, "{best:?}");
}
