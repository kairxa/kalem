use std::collections::HashMap;
use std::time::Instant;

use super::memory::{project, series};
use crate::core::ai::book::{self, Book, Scene};
use crate::core::ai::context::{assemble, whole_book};
use crate::core::ai::model::*;
use crate::core::ai::retrieve::{Index, Kind};
use crate::core::ai::tokens::tokens;
use crate::core::fs::StdFs;
use crate::core::tests::open;

fn mem(id: &str, summary: &str) -> SceneMemory {
    SceneMemory {
        v: 1,
        id: id.into(),
        hash: "h".into(),
        provider: AiProviderId::Ollama,
        model: "llama3.2".into(),
        built: "2026-10-25T10:00:00+07:00".into(),
        summary: summary.into(),
        who: Vec::new(),
        place: Vec::new(),
        when: Some("the night of the festival".into()),
        changes: vec!["Kai leaves the city.".into()],
        entries: Vec::new(),
        tokens: AiTokens::default(),
        shape: None,
    }
}

fn top(ix: &Index, q: &str, kinds: Option<&[Kind]>) -> Vec<String> {
    ix.search(q, kinds, 10).into_iter().map(|h| h.id).collect()
}

#[test]
fn queries_find_the_right_docs() {
    let (_tmp, _root, p) = project();
    let book = book::from_project(&p, &StdFs).unwrap();
    let m = mem(
        "r8w1n0te",
        "On the rooftop Kai says goodbye before the festival.",
    );
    let ix = Index::build(&book, &[&m]);
    assert_eq!(
        top(&ix, "the last train left", Some(&[Kind::Scene]))[0],
        "e5k1m3wz"
    );
    assert_eq!(top(&ix, "hujan peron", None)[0], "k7f3q2xd");
    assert_eq!(top(&ix, "駅", None), ["e5k1m3wz"]);
    assert_eq!(top(&ix, "upacara lentera", None)[0], "l4nt3rn0");
    assert_eq!(
        ix.search("lantern", None, 1)[0].kind,
        Kind::Lore,
        "the lore entry"
    );
    assert_eq!(
        top(&ix, "Mara Kisaragi", Some(&[Kind::Codex]))[0],
        "m4ta8ke1"
    );
    assert_eq!(
        top(&ix, "goodbye festival", Some(&[Kind::Memory])),
        ["r8w1n0te"]
    );
    assert!(top(&ix, "zeppelin", None).is_empty());
}

#[test]
fn title_beats_body() {
    let scene = |id: &str, title: &str, body: &str| Scene {
        id: id.into(),
        title: title.into(),
        body: body.into(),
        ..Default::default()
    };
    let book = Book {
        scenes: vec![
            scene(
                "aaaaaaa1",
                "Morning",
                "The lanterns burned all night by the water and the ferry.",
            ),
            scene(
                "aaaaaaa2",
                "Lanterns",
                "Everyone slept by the water while the ferry waited there.",
            ),
            scene(
                "aaaaaaa3",
                "Evening",
                "Nothing at all happens in this one, only the quiet ferry.",
            ),
        ],
        ..Default::default()
    };
    let ix = Index::build(&book, &[]);
    assert_eq!(top(&ix, "lanterns", None), ["aaaaaaa2", "aaaaaaa1"]);
}

#[test]
fn assemble_whole_or_retrieval() {
    let (_tmp, _root, p) = project();
    let book = book::from_project(&p, &StdFs).unwrap();
    let mems: HashMap<String, SceneMemory> = [
        ("k7f3q2xd", "Mara waits at Gambir; Kai never comes."),
        ("r8w1n0te", "On the rooftop Kai says goodbye."),
    ]
    .into_iter()
    .map(|(id, s)| (id.to_string(), mem(id, s)))
    .collect();
    let whole = whole_book(&book);
    let wt = tokens(&whole);
    let c = assemble(&book, &mems, wt, "rooftop");
    assert!(c.whole);
    assert_eq!(c.text, whole);
    let pos: Vec<usize> = book
        .scenes
        .iter()
        .map(|s| c.text.find(&format!("({})", s.id)).unwrap())
        .collect();
    assert!(pos.windows(2).all(|w| w[0] < w[1]), "binder order");
    assert!(c.text.contains("Comes home to Jakarta."));
    assert!(c.text.contains("## Scene S1: Stasiun Gambir (k7f3q2xd)\n"));
    assert_eq!(
        c.keys,
        book.scenes.iter().map(|s| s.id.clone()).collect::<Vec<_>>()
    );
    assert!(!c.text.contains("{>>"), "comments stripped");

    let c = assemble(&book, &mems, wt - 1, "rooftop city");
    assert!(!c.whole);
    assert!(c.tokens < wt);
    assert!(
        c.text
            .contains("- Mara Kisaragi (character): Comes home to Jakarta.")
    );
    let a = c.text.find("- S1 Stasiun Gambir: Mara waits").unwrap();
    let b = c.text.find("- S2 The Rooftop: On the rooftop").unwrap();
    assert!(a < b, "summaries in binder order");
    assert_eq!(
        c.scenes.first().map(String::as_str),
        Some("r8w1n0te"),
        "best scene first"
    );
    assert_eq!(c.keys, ["k7f3q2xd", "r8w1n0te"]);
    assert!(c.text.contains("## Scene S2: The Rooftop (r8w1n0te)"));

    for budget in (0..=wt).step_by(7) {
        let c = assemble(&book, &mems, budget, "Mara");
        assert!(c.tokens <= budget, "{budget}: {}", c.tokens);
        assert_eq!(c.tokens, tokens(&c.text));
    }
}

#[test]
#[ignore = "timing: scripts/check-m1.sh runs it alone (cargo test -- --ignored --test-threads=1)"]
fn series_index_budget() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("series");
    series(&root);
    let p = open(&root);
    let book = book::from_project(&p, &StdFs).unwrap();
    let (mut built, mut query) = (std::time::Duration::MAX, std::time::Duration::MAX);
    let mut hits = Vec::new();
    for _ in 0..3 {
        let start = Instant::now();
        let ix = Index::build(&book, &[]);
        built = built.min(start.elapsed());
        let start = Instant::now();
        hits = ix.search("lighthouse lantern ferry pelabuhan", None, 10);
        query = query.min(start.elapsed());
    }
    println!(
        "M9a #16: index of {} scenes {} ms, query {} ms",
        book.scenes.len(),
        built.as_millis(),
        query.as_millis()
    );
    assert_eq!(hits.len(), 10);
    assert!(built.as_millis() <= 500, "{built:?}");
    assert!(query.as_millis() <= 20, "{query:?}");
}
